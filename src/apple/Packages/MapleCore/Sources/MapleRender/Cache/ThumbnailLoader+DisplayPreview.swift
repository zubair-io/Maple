// ThumbnailLoader+DisplayPreview.swift — the `.maple/previews` 1280 px
// display tier behind the Preview screen's thumbnail → display-res swap
// (spec §3 of docs/superpowers/specs/2026-07-06-fast-preview-and-phone-card-
// editor-design.md, slice A1).
//
// Split from ThumbnailLoader.swift for the file-size budget; shares the
// actor's decode-slot gate and in-flight coalescing map. Encodes to AVIF via
// the shared `ThumbnailEncoder` — same format as the 256px thumbnail tier,
// but at the display-preview long edge + quality (#2009: the whole preview
// tier moved onto the canonical cross-platform `<filename>.avif` contract).

import CoreImage
import Foundation
import ImageIO
import os

private let displayPreviewLogger = Logger(
  subsystem: "app.justmaple.aperture", category: "DisplayPreview")

extension ThumbnailLoader {
  /// AVIF quality for the display-preview tier on ImageIO's 0…1 lossy scale
  /// (~70 in the cross-platform contract's 0–100 terms). Higher than the
  /// 256px thumbnail tier's `ThumbnailEncoder.quality` (0.5): a preview is
  /// the largest on-screen surface below full develop, so it favors fidelity
  /// over file size.
  public static let displayPreviewAvifQuality: CGFloat = 0.7

  /// Long-edge target for the display-preview tier at
  /// `MapleSidecarPaths.previewURL` (`.maple/previews/<filename>.avif`). 1280
  /// is the canonical cross-platform preview size (#2009) — server, Apple,
  /// and Web all render the internal preview at this long edge; the pano
  /// stitcher pre-seeds it (#1365) and `EditSession` cold-open seeding reads
  /// it.
  public static let displayPreviewLongEdge: CGFloat = 1_280

  /// Scale a rendered CIImage to `displayPreviewLongEdge` (never upscaling)
  /// and AVIF-encode it at `displayPreviewAvifQuality`. The single encoder
  /// for the display-preview tier: the Browse-grid cold-generate path and
  /// the editor's idle/exit preview persist (`EditSession`) both go through
  /// it, so both write byte-identical `<filename>.avif` files. Returns nil on
  /// an encode failure.
  public nonisolated static func encodeDisplayPreview(from rendered: CIImage) -> Data? {
    let extent = rendered.extent
    let longEdge = max(extent.width, extent.height)
    let scale = longEdge > 0 ? min(1.0, displayPreviewLongEdge / longEdge) : 1.0
    let scaled = rendered.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
    return ThumbnailEncoder.encode(
      scaled, ctx: displayPreviewCIContext, quality: displayPreviewAvifQuality)
  }

  /// Below this long edge an embedded thumbnail is not worth swapping in:
  /// EXIF thumbs are ~160 px — worse than the grid thumbnail already on
  /// screen — while real embedded previews are ≥ 1024 on every modern body.
  private static let minUsefulEmbeddedLongEdge = 1_024

  /// Shared CIContext for the nonisolated static encode path below —
  /// `CIContext` is heavyweight to allocate and thread-safe to share
  /// (mirrors `posterCIContext` in ThumbnailLoader.swift), so fast paging
  /// never pays a per-encode context allocation.
  private static let displayPreviewCIContext = CIContext()

  /// Display-resolution AVIF for a URL-backed asset — the Preview screen's
  /// second tier (the thumbnail paints first, this swaps in when it
  /// resolves).
  ///
  /// Order of attempts:
  ///   1. Source-stamped `.maple/previews/<filename>.avif` on disk — written by a
  ///      previous call, the pano stitcher (#1365), or the editor's
  ///      idle/exit preview persist (`EditSession`, #2009).
  ///   2. Sidecar develop: regenerate authored adjustments and film from a
  ///      validated XMP snapshot (#3973/#5346). Non-RAW sources use the same
  ///      bounded bitmap chain as the editor, including crop. Failed sidecar
  ///      reads or renders return nil instead of camera-original pixels.
  ///   3. Generate from the camera's embedded JPEG preview (never an
  ///      Apple-RAW full decode — its rendering diverges from the Maple
  ///      pipeline), AVIF-encode + persist to `.maple/previews/`, and return
  ///      the bytes. Non-RAW bitmaps with no useful embedded thumb decode
  ///      exactly, so they synthesize at target instead.
  ///
  /// Returns nil when no tier is available (failed sidecar develop, RAW without
  /// an embedded preview, video/stub/audio) — the caller keeps showing the
  /// thumbnail, which is never wrong, just lower-res.
  ///
  /// A fresh preview already on disk is served before any decode slot is
  /// taken, so opening Preview never queues behind grid thumbnail decodes (#6017).
  public nonisolated func loadDisplayPreview(for asset: AssetRef) async -> Data? {
    guard let url = asset.primaryURL, !asset.isVideo else { return nil }
    let ext = url.pathExtension.lowercased()
    if StubExtensions.all.contains(ext) || AudioExtensions.all.contains(ext) {
      return nil
    }
    let scope = asset.scopeParentURL ?? url.deletingLastPathComponent()
    let stored = try? await FileReads.run(url) {
      Self.scopedFreshDisplayPreviewData(assetURL: url, scope: scope)
    }
    if let stored { return stored }
    guard !Task.isCancelled,
      let memoryKey = try? await FileReads.run(url, { ThumbnailDiskCache.memoryKey(for: url) })
    else { return nil }
    return await joinDisplayPreviewProducer(
      for: asset, url: url, memoryKey: memoryKey, scope: scope)
  }

  private nonisolated static func scopedFreshDisplayPreviewData(assetURL: URL, scope: URL) -> Data?
  {
    let accessing = scope.startAccessingSecurityScopedResource()
    defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
    return freshDisplayPreviewData(
      previewURL: MapleSidecarPaths.previewURL(for: assetURL), assetURL: assetURL)
  }

  private func joinDisplayPreviewProducer(
    for asset: AssetRef, url: URL, memoryKey: String, scope: URL
  ) async -> Data? {

    // Coalesce duplicate requests (a pager scrub can ask for the same
    // page twice) under a namespaced key so it never collides with the
    // 256 px thumbnail entries in the same map. The check + task creation
    // + map insert below run with NO intervening `await`, so no second
    // caller can interleave and start a duplicate; the decode-slot wait
    // happens INSIDE the task instead of before the insert (which would
    // suspend the actor mid-registration and reopen the race — Jules
    // review, PR #1907).
    let coalescingKey = "display-preview:" + memoryKey
    if let existing = inFlight[coalescingKey], !existing.isCancelled {
      return await awaitThumbnail(existing)
    }

    let isRaw = asset.isRaw
    let task = startLocalProducer(key: coalescingKey, slotPriority: .interactive) { [self] in
      await Self.produceDisplayPreview(loader: self, url: url, scope: scope, isRaw: isRaw)
    }
    return await awaitThumbnail(task)
  }

  /// The synchronous produce path: serve the fresh cached tier, develop a RAW
  /// sidecar if present, otherwise generate from the embedded preview and persist.
  /// Runs on a detached task under the decode-slot gate.
  private nonisolated static func produceDisplayPreview(
    loader: ThumbnailLoader, url: URL, scope: URL, isRaw: Bool
  ) async -> Data? {
    let accessing = scope.startAccessingSecurityScopedResource()
    defer { if accessing { scope.stopAccessingSecurityScopedResource() } }

    let previewURL = MapleSidecarPaths.previewURL(for: url)
    guard
      let stored = try? await FileReads.run(
        url,
        {
          (
            preview: freshDisplayPreviewData(previewURL: previewURL, assetURL: url),
            sourceSignature: LocalDerivativeSourceStamp.signature(for: url)
          )
        })
    else { return nil }
    if let cached = stored.preview { return cached }
    let sourceSignature = stored.sourceSignature
    let developed: Data?
    let gridThumbnail: SiblingBitmap?
    do {
      if isRaw {
        let rendered =
          try await FileReads.run(url, { Self.hasRawSidecar(at: url) })
          ? loader.developRawSidecar(
            at: url, targetLongEdge: displayPreviewLongEdge,
            quality: displayPreviewAvifQuality,
            sibling: await decodableCachedThumbnail(for: url, priority: .interactive) == nil
              ? .gridThumbnail : nil,
            priority: .interactive)
          : nil
        developed = rendered?.data
        gridThumbnail = rendered?.sibling
      } else {
        gridThumbnail = nil
        developed = try await renderNonRawSidecarDerivative(
          at: url, targetLongEdge: displayPreviewLongEdge,
          quality: displayPreviewAvifQuality)
      }
    } catch is CancellationError {
      return nil
    } catch {
      displayPreviewLogger.error(
        "sidecar preview failed for \(url.lastPathComponent, privacy: .public): \(error.localizedDescription, privacy: .public)"
      )
      return nil
    }
    let made = try? await FileReads.run(url) { () -> (data: Data, isStored: Bool)? in
      if !isRaw && developed == nil && sidecarHasVisualEdits(assetURL: url) { return nil }
      guard LocalDerivativeSourceStamp.matches(sourceSignature, for: url),
        let data = developed ?? displayPreviewAVIF(at: url, isRaw: isRaw)
      else { return nil }
      let isStored = DisplayPreviewStore.shared.store(
        data, assetURL: url, sourceSignature: sourceSignature, keepFresh: false)
      // Only changed-source pixels are rejected; disk-cache writes are best-effort.
      guard LocalDerivativeSourceStamp.matches(sourceSignature, for: url) else { return nil }
      return (data, isStored)
    }
    guard let (data, isStored) = made else { return nil }
    if isStored, let gridThumbnail {
      Self.storeSiblingLater(gridThumbnail, scope: scope) { thumbnail in
        _ = await ThumbnailDiskCache.shared.storeThumbnailDataIfCurrent(
          thumbnail, for: url, sourceSignature: sourceSignature)
      }
    }
    return data
  }

  /// A sidecar may legitimately be a little newer than the preview the
  /// editor wrote for it: the editor persists the preview on an idle
  /// debounce + on exit, while the sidecar lands on the 750 ms debounced
  /// autosave — so on editor exit the sidecar's mtime can trail the
  /// preview's by up to a couple of seconds. Within this window the preview
  /// is the developed render OF that sidecar, not a stale artifact. An
  /// externally synced edit (the case the staleness check below exists for)
  /// arrives minutes-to-days later.
  private static let sidecarAutosaveSlack: TimeInterval = 10

  /// Bytes of the cached display preview when it is fresh; nil on a miss
  /// or a stale entry. Fresh means:
  ///   - at least as new as the asset file, AND
  ///   - not superseded by a visually-edited sidecar written after it
  ///     (beyond the autosave slack) — e.g. an edit synced from another
  ///     device while a camera-original preview sits on disk. Serving that
  ///     preview would swap camera-original pixels over an edited
  ///     thumbnail (Copilot review, PR #1907). Suppressing the swap keeps
  ///     the thumbnail — never wrong, just lower-res — until the render
  ///     paths write a developed tier.
  nonisolated static func freshDisplayPreviewData(
    previewURL: URL, assetURL: URL
  ) -> Data? {
    // No version marker (#2009): the canonical `<filename>.avif` scheme is
    // itself the version boundary — a preview written under the old
    // `<key>_1600.jpg` scheme lives at a different path this reader never
    // consults, so there is nothing stale to gate out here.
    let fm = FileManager.default
    let legacyURL = MapleSidecarPaths.legacyPreviewURL(for: assetURL)
    guard
      let previewMtime = PlainFileStat.modificationDate(atPath: previewURL.path)
        ?? (MapleSidecarPaths.adoptLegacyDerivative(
          at: previewURL, legacy: legacyURL, fileManager: fm)
          ? PlainFileStat.modificationDate(atPath: previewURL.path) : nil)
    else { return nil }
    guard LocalDerivativeSourceStamp.isFresh(previewURL, for: assetURL) else { return nil }
    let assetMtime = PlainFileStat.modificationDate(atPath: assetURL.path)
    guard assetMtime.map({ previewMtime >= $0 }) ?? true else { return nil }

    let sidecarMtime = PlainFileStat.modificationDate(
      atPath: SidecarPath.sidecarURL(for: assetURL).path)
    let supersededByEdit =
      sidecarMtime.map {
        $0.timeIntervalSince(previewMtime) > sidecarAutosaveSlack
          && sidecarHasVisualEdits(assetURL: assetURL)
      } ?? false
    guard !supersededByEdit else { return nil }

    guard let data = try? Data(contentsOf: previewURL) else { return nil }
    guard ThumbnailLoader.isUsableImageData(data) else {
      try? fm.removeItem(at: previewURL)
      return nil
    }
    return data
  }

  /// True when a sidecar exists next to `assetURL` and parses to a model
  /// with visual (non-WB) adjustments. An unparseable sidecar counts as
  /// edited — serving camera-original pixels over an unknown edit state is
  /// the failure mode this gate exists to prevent.
  private nonisolated static func sidecarHasVisualEdits(assetURL: URL) -> Bool {
    let sidecar = SidecarPath.sidecarURL(for: assetURL)
    guard let data = try? Data(contentsOf: sidecar) else { return false }
    guard let (model, _) = try? XMPParser.parse(data: data) else { return true }
    return model.isVisuallyEditedBeyondWhiteBalance
  }

  /// RAWs use the shared Rust embedded-camera extractor. An Apple-RAW
  /// full decode renders differently from Maple and must never be persisted
  /// as this asset's preview. Non-RAW bitmaps decode exactly via ImageIO,
  /// so when their embedded thumb is too small to be useful they
  /// synthesize one from the full image instead. The ImageIO thumbnail is
  /// already capped at `displayPreviewLongEdge`, so the CGImage is
  /// AVIF-encoded directly (no second downscale).
  private nonisolated static func displayPreviewAVIF(at url: URL, isRaw: Bool) -> Data? {
    if isRaw {
      return embeddedCameraAVIF(
        at: url, targetLongEdge: displayPreviewLongEdge, quality: displayPreviewAvifQuality)
    }
    guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
    let targetPx = Int(displayPreviewLongEdge)
    let embeddedOpts: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: false,
      kCGImageSourceCreateThumbnailFromImageIfAbsent: false,
      kCGImageSourceThumbnailMaxPixelSize: targetPx,
      kCGImageSourceCreateThumbnailWithTransform: true,
      kCGImageSourceShouldCache: false,
    ]
    let embedded = CGImageSourceCreateThumbnailAtIndex(src, 0, embeddedOpts as CFDictionary)
    let usable: CGImage? = {
      if let embedded,
        max(embedded.width, embedded.height) >= minUsefulEmbeddedLongEdge
      {
        return embedded
      }
      let decodeOpts: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceThumbnailMaxPixelSize: targetPx,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceShouldCache: false,
      ]
      return CGImageSourceCreateThumbnailAtIndex(src, 0, decodeOpts as CFDictionary)
    }()
    guard let cg = usable else { return nil }
    return ThumbnailEncoder.encode(cg, quality: displayPreviewAvifQuality)
  }
}
