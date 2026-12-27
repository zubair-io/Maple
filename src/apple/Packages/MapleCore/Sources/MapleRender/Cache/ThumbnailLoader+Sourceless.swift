// ThumbnailLoader+Sourceless.swift — the thumbnail path for assets with no
// filesystem URL (PhotoKit, SMB): the source's own thumbnail
// first, then a render from the original's bytes.

import CoreImage
import Foundation

extension ThumbnailLoader {
  /// Sourceless entry point — for assets without a filesystem URL (PhotoKit,
  /// SMB). Order of attempts:
  ///   1. Disk cache hit on the asset's stable id, unless the source's change
  ///      token says its thumbnail has been replaced since.
  ///   2. `source.thumb(for:)` — the on-share `.maple/thumbs/` or PhotoKit
  ///      fast path.
  ///   3. Render-from-bytes fallback: `bytesProvider` → ImageIO for a
  ///      JPEG/HEIC/PNG, `PipelineRenderer.render(rawBytes:hint:)` for a RAW
  ///      → AVIF at 256 px long edge → cache.
  ///
  /// Returns `nil` when no path produced bytes (share unreachable, renderer
  /// failure, etc.).
  ///
  /// Nonisolated so a cache hit never queues behind the loader actor (#6017).
  public nonisolated func load(
    for asset: AssetRef,
    from source: (any ImageSource)?
  ) async -> Data? {
    // Determine cache key. Sourceless assets prefer their stable id;
    // filesystem-shaped assets fall through to the URL-keyed overload.
    if let url = asset.primaryURL {
      return await load(for: url, scopeParentURL: asset.scopeParentURL)
    }
    guard !Task.isCancelled else { return nil }
    let key = asset.sourcelessThumbnailKey

    let token = Self.imageRef(of: asset).flatMap { source?.thumbnailChangeToken(for: $0) }
    if let hit = await ThumbnailDiskCache.shared.thumbnailData(forKey: key, currentToken: token) {
      return hit
    }

    guard !Task.isCancelled else { return nil }
    return await joinSourcelessProducer(for: asset, key: key, from: source)
  }

  /// The source has a new thumbnail for `asset` (#6392). Drops the cached
  /// one, and a fetch that started before neither hands its answer to a
  /// later load nor stores it.
  public func replaceSourcelessThumbnail(of asset: AssetRef) async {
    guard asset.primaryURL == nil else { return }
    let key = asset.sourcelessThumbnailKey
    inFlight.removeValue(forKey: "sourceless:" + key)
    await ThumbnailDiskCache.shared.removeThumbnail(forKey: key)
  }

  private func joinSourcelessProducer(
    for asset: AssetRef, key: String, from source: (any ImageSource)?
  ) async -> Data? {

    // 2. Coalesce duplicate requests, same no-await-between-check-and-
    //    insert contract as the URL-keyed overload above (this path
    //    previously had no coalescing at all: two cells requesting the
    //    same PhotoKit/SMB asset each ran their own fetch +
    //    render). Namespaced so a stable id can never collide with the
    //    URL overload's `memoryKey(for:)` keys.
    let coalescingKey = "sourceless:" + key
    if let existing = inFlight[coalescingKey], !existing.isCancelled {
      return await awaitThumbnail(existing)
    }

    let provider = asset.bytesProvider
    let hint = asset.hintExtension ?? ""
    let ref = Self.imageRef(of: asset)
    // A fetch already on the wire finishes and fills the cache when its last
    // cell scrolls away, instead of being cancelled into the original's read.
    let waitsOnNetwork = source?.thumbnailsWaitOnNetwork ?? false
    let task = startLocalProducer(key: coalescingKey, gate: waitsOnNetwork ? .sourceFetch : .decode)
    {
      await self.produceSourcelessThumbnail(
        source: source, ref: ref, key: key, coalescingKey: coalescingKey,
        provider: provider, hint: hint)
    }
    return await awaitThumbnail(task)
  }

  /// A failure to reach the source, as opposed to the source answering that
  /// it has no thumbnail. Re-reading the whole original over the same
  /// unreachable share cannot succeed where a few-KB thumbnail failed.
  nonisolated static func isTransientSourceFailure(_ error: any Error) -> Bool {
    error is URLError || error is CancellationError
  }

  private nonisolated func produceSourcelessThumbnail(
    source: (any ImageSource)?, ref: ImageRef?, key: String, coalescingKey: String,
    provider: (@Sendable () async throws -> Data)?, hint: String
  ) async -> Data? {
    let token = ref.flatMap { source?.thumbnailChangeToken(for: $0) }
    let removals = await ThumbnailDiskCache.shared.sourcelessRemovalCount(forKey: key)
    if let source, let ref {
      let fetched: Result<Data?, any Error> = await {
        do { return .success(try await source.thumb(for: ref)) } catch { return .failure(error) }
      }()
      if case .success(let bytes?) = fetched {
        guard !Task.isCancelled else { return nil }
        await ThumbnailDiskCache.shared.storeThumbnailData(
          bytes, forKey: key, token: token, unlessRemovedSince: removals)
        return bytes
      }
      if case .failure(let error) = fetched, Self.isTransientSourceFailure(error) { return nil }
    }

    // Fallback: read the original and render it here. Only worth starting
    // while a cell still wants this thumbnail, and never for an original
    // that already failed to render.
    guard let provider, await fallbackIsWanted(key: key, coalescingKey: coalescingKey),
      let place = await tradeSlotForOriginalSlot(coalescingKey: coalescingKey)
    else { return nil }
    let rendered = await renderFallback(
      provider: provider, hint: hint, key: key, source: source, ref: ref, token: token,
      removals: removals)
    await place.end()
    return rendered
  }

  // Built once per path: the SMB location pins the read and write-back to the
  // copy and share that listed it (#5051).
  private static func imageRef(of asset: AssetRef) -> ImageRef? {
    asset.stableID.map {
      ImageRef(
        id: $0, displayName: asset.displayName, smbPath: asset.smbPath,
        smbSourceID: asset.smbSourceID)
    }
  }

  private func fallbackIsWanted(key: String, coalescingKey: String) -> Bool {
    !unrenderableSourcelessKeys.contains(key) && waiterCount(forKey: coalescingKey) > 0
  }

  /// The producer's slot is for the small request to the source: one that
  /// moves on to reading the original hands it to the next queued tile, and
  /// waits for its place inactive, so a cell that scrolls away cancels it.
  private func tradeSlotForOriginalSlot(
    coalescingKey: String
  ) async -> BoundedAsyncSemaphore.Lease? {
    let producer = Self.producerID
    if let producer {
      setProducerActive(producer, false)
      await giveBackSlot(producer)
    }
    let place = try? await originalSlots.lease(
      limit: longWorkLimit,
      onExpiry: { [weak self] in if let producer { await self?.markOverdue(producer) } })
    guard let place else { return nil }
    guard !Task.isCancelled, waiterCount(forKey: coalescingKey) > 0 else {
      await place.end()
      return nil
    }
    if let producer { setProducerActive(producer, true) }
    return place
  }

  private nonisolated func renderFallback(
    provider: @Sendable () async throws -> Data, hint: String, key: String,
    source: (any ImageSource)?, ref: ImageRef?, token: String?, removals: Int
  ) async -> Data? {
    guard let bytes = try? await provider(), !Task.isCancelled,
      let slot = try? await decodeSlots.lease(limit: slotLimit)
    else { return nil }
    let rendered = try? await BlockingWork.run(qos: .utility) {
      Self.fallbackThumbnails(from: bytes, hint: hint)
    }
    await slot.end()
    guard let encoded = rendered else {
      // One that was cancelled says nothing about the original.
      guard !Task.isCancelled else { return nil }
      await markUnrenderable(key)
      return nil
    }
    await Self.persistFallbackRender(
      localData: encoded.local, onShareData: encoded.onShare,
      key: key, source: source, ref: ref, token: token, unlessRemovedSince: removals)
    return encoded.local
  }

  private func markUnrenderable(_ key: String) {
    unrenderableSourcelessKeys.insert(key)
  }

  /// The local-grid thumbnail and the on-share write-back candidate (#2690),
  /// both encoded from one decode. The candidate uses the canonical shared
  /// contract (512 px / q0.55, the API's `THUMB_LONG_EDGE_PX` /
  /// `THUMB_AVIF_QUALITY`), never the smaller local-grid size: the API never
  /// re-renders over a fresher shared file, so a small one would stick for
  /// every other client.
  nonisolated static func fallbackThumbnails(
    from bytes: Data, hint: String
  ) -> (local: Data, onShare: Data?)? {
    if NonRawImageExtensions.all.contains(hint.lowercased()) {
      guard let image = orientedNonRawImage(from: bytes),
        let local = downscaledNonRawAVIF(image)
      else { return nil }
      return (
        local,
        downscaledNonRawAVIF(
          image, targetLongEdge: MapleThumbCacheKey.onShareThumbLongEdgePx,
          quality: MapleThumbCacheKey.onShareThumbAVIFQuality)
      )
    }
    guard let image = try? PipelineRenderer.render(rawBytes: bytes, hint: hint, quality: .preview),
      let local = encodeThumbnail(image, ctx: staticEncodeCIContext)
    else { return nil }
    return (
      local,
      encodeThumbnail(
        image, ctx: staticEncodeCIContext,
        targetLongEdge: MapleThumbCacheKey.onShareThumbLongEdgePx,
        quality: MapleThumbCacheKey.onShareThumbAVIFQuality)
    )
  }

  /// Persists a render-from-bytes fallback's output: stores `localData`
  /// (the local-grid-sized AVIF) in `ThumbnailDiskCache`, and — when the
  /// source has somewhere shared to put it — fires the on-share
  /// write-back as an UNSTRUCTURED, un-awaited `Task` rather than
  /// `await`ing `source.writeThumb` inline.
  ///
  /// This is deliberate (#2690 review): `writeThumb` for `SMBSource` is
  /// up to four network round trips (create-directory, temp write,
  /// best-effort remove, rename) over SMB. Awaiting it here would hold
  /// BOTH the caller of `load(for:from:)` (a grid cell, on a cold
  /// 200-asset browse that's every cell in the grid) and the decode-slot
  /// gate (released by the caller right after this function returns)
  /// through that network round-trip chain — serializing the whole grid
  /// behind SMB writes on a slow share, which is worse than not having
  /// an on-share cache at all. Firing detached lets this function — and
  /// therefore `load(for:from:)` — return as soon as the LOCAL cache
  /// write lands, exactly like the disk-cache-only behavior before
  /// `writeThumb` existed; the write-back completes independently and
  /// its result is never observed by the caller (by design — see
  /// `ImageSource.writeThumb`'s doc comment on why it can't throw).
  ///
  /// Split out from the render closure specifically so this dispatch
  /// behavior is unit-testable without a real RAW decode (no FFI-mocking
  /// seam exists for `PipelineRenderer` — see `ThumbnailLoaderTests.swift`'s
  /// header) — `ThumbnailLoaderWriteBackTests` drives THIS function
  /// directly with a gated stub source to pin "returns before the
  /// write-back completes" and "write-back receives the right bytes/ref."
  static func persistFallbackRender(
    localData: Data, onShareData: Data?, key: String,
    source: (any ImageSource)?, ref: ImageRef?, token: String? = nil,
    unlessRemovedSince removals: Int? = nil
  ) async {
    await ThumbnailDiskCache.shared.storeThumbnailData(
      localData, forKey: key, token: token, unlessRemovedSince: removals)
    guard let source, let ref, let onShareData else { return }
    Task.detached(priority: .background) {
      await source.writeThumb(onShareData, for: ref)
    }
  }
}
