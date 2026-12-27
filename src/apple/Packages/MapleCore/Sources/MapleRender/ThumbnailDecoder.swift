// ThumbnailDecoder.swift — off-main, downsampling, decode-once thumbnail decode.
//
// The browse/grid surfaces used to decode thumbnail bytes to a `CGImage`
// *synchronously inside `ThumbnailImage.body`* (`CGImageSourceCreateWithData`
// + `CGImageSourceCreateImageAtIndex`). SwiftUI evaluates `body` on the main
// actor, so on a cold grid open N visible tiles each decoded their AVIF on the
// main thread back-to-back, and every subsequent body re-evaluation re-decoded
// the same bytes from scratch — the browse-grid lockup / scroll jank.
//
// Two things made it worse than "one decode per tile":
//   1. No decoded-image memoization: `body` re-runs constantly (state, scroll,
//      hover, overlay changes) and each run re-decoded.
//   2. `CGImageSourceCreateImageAtIndex` returns a *lazily* decoded image — the
//      actual pixel decode is deferred to draw time, which lands back on the
//      main thread during scroll.
//
// This decoder fixes all three: it decodes off the calling actor into a plain
// bitmap with nothing left to decode at draw time (downsampling larger sources
// via `CGImageSourceCreateThumbnailAtIndex` first), and caches the result keyed
// on the encoded bytes so identical thumbnails are decoded exactly once across
// every cell and surface that requests them.
//
// Pure ImageIO/CoreGraphics — no SwiftUI, no platform (`AppKit`/`UIKit`) types —
// so it lives in MapleCore, compiles for every platform the package targets,
// and is exercised directly by `swift test` (`ThumbnailDecoderTests`).

import CoreGraphics
import Foundation
import ImageIO

/// Decodes encoded thumbnail bytes (AVIF/JPEG/PNG/…) into eagerly-decoded,
/// downsampled `CGImage`s off the main actor, memoizing by a lightweight
/// caller-supplied key.
public enum ThumbnailDecoder {

  /// Long-edge cap of the decoded bitmap, in pixels. The grid's stored thumbs
  /// are 512 px (2× the 256 px grid tier), so 512 preserves full fidelity for
  /// the largest grid cells while still forcing an eager, correctly-sized
  /// bitmap for smaller ones. A source already ≤ this is never upscaled.
  public static let maxPixelSize = 512

  /// Decoded-image cache, keyed by a lightweight caller-supplied string (the
  /// grid item's stable id / cloud abs-path), NOT the raw bytes. Byte keys
  /// would strongly retain a copy of every encoded thumbnail purely as a key,
  /// and every lookup would hash / `memcmp` the whole byte array — the exact
  /// main-thread cost this type exists to remove, since `cachedImage(forKey:)`
  /// is read synchronously in `ThumbnailImage`. A string key is O(1). The
  /// budget counts decoded bytes (a 512 px bitmap is ~0.75 MB), evicts least
  /// recently used first, and never evicts a tile a grid shows (#6464, A38).
  static let cache = PinnedImageCache(limitBytes: budgetBytes) {
    ThumbnailWantedSet.shared.isShown(decodeKey: $0)
  }

  #if os(macOS)
    static let budgetBytes = 192 * 1024 * 1024
  #else
    static let budgetBytes = 96 * 1024 * 1024
  #endif

  /// A free slot goes to the best-ranked tile a grid shows, then to unranked
  /// work in arrival order.
  private static let decodeSlots = BoundedAsyncSemaphore(value: 4) {
    ThumbnailWantedSet.shared.rank(forDecodeKey: $0)
  }
  /// A decode out for longer gives its slot to the next tile (#6860).
  private static let decodeLimit = Duration.seconds(8)

  /// Evict unshown bitmaps until the cache is back under budget; called when
  /// a grid's shown set changes.
  static func trimToBudget() {
    cache.trim(to: budgetBytes)
  }

  /// Keep only what a grid shows. Called on memory pressure.
  public static func handleMemoryPressure() {
    cache.trim(to: 0)
  }

  /// Decode `data` into an eagerly-decoded, downsampled `CGImage`, off the
  /// main actor, caching the result under `key`. Returns a cached instance
  /// when `key` was decoded before, `nil` when the bytes are not a decodable
  /// image or the calling task has been cancelled.
  ///
  /// `key` is a lightweight stable identifier for the asset (e.g. the grid
  /// item id) — never the bytes. Callers that show the same asset at the same
  /// tier reuse one decoded bitmap; callers must pick keys that already encode
  /// content identity (the grid ids do), so a stale key never maps to fresh
  /// bytes.
  ///
  /// Call this from a view's `.task` (never from `body`). The bounded
  /// off-actor decode keeps bursts of cached AVIF arrivals from consuming
  /// every cooperative worker while the main thread is scrolling. Queued
  /// work observes the caller's cancellation before touching ImageIO.
  public static func image(for data: Data, key: String) async -> CGImage? {
    if let cached = cache.object(forKey: key) { return cached }

    // Scrolled past before the decode started — don't burn a decode on a
    // tile that's no longer visible.
    guard !Task.isCancelled else { return nil }
    guard let slot = try? await decodeSlots.lease(rankKey: key, limit: decodeLimit)
    else { return nil }
    // A different surface may have populated the cache while we queued.
    var decoded = cache.object(forKey: key)
    if decoded == nil { decoded = await decodeOffPool(data) }
    await slot.end()

    guard let decoded else { return nil }
    return storeUnlessCached(decoded, forKey: key)
  }

  private static func decodeOffPool(_ data: Data) async -> CGImage? {
    (try? await PictureDecoding.run { decodeSync(data) }) ?? nil
  }

  /// Serializes every cache write that must not interleave with another
  /// writer's check, so a refresh landing mid-decode is never overwritten.
  private static let storeLock = NSLock()

  /// A refresh may have replaced the entry while this decode ran; keep it.
  /// A final bitmap retires the camera seed shown in its place (A38).
  static func storeUnlessCached(_ image: CGImage, forKey key: String) -> CGImage {
    storeLock.withLock {
      if let current = cache.object(forKey: key) { return current }
      cache.set(image, forKey: key)
      retireSupersededBitmaps(keeping: [key])
      return image
    }
  }

  static func storeReplacing(_ image: CGImage, keys: [String]) {
    storeLock.withLock {
      for key in keys { cache.set(image, forKey: key) }
      retireSupersededBitmaps(keeping: Set(keys))
    }
  }

  static func removeImages(forKeys keys: [String]) {
    storeLock.withLock { for key in keys { cache.remove(forKey: key) } }
  }

  /// A final bitmap retires its camera seed, and for a shown photo (pinned,
  /// so never evicted) every other revision's bitmap too.
  private static func retireSupersededBitmaps(keeping kept: Set<String>) {
    let finals = kept.filter { !$0.hasPrefix(ThumbnailWantedSet.cameraPrefix) }
    for key in finals { cache.remove(forKey: ThumbnailWantedSet.cameraPrefix + key) }
    let shownIDs = Set(finals.compactMap { ThumbnailWantedSet.shared.shownID(forDecodeKey: $0) })
    guard !shownIDs.isEmpty else { return }
    cache.removeAll { key in
      !kept.contains(key) && shownIDs.contains { ThumbnailWantedSet.decodeKey(key, belongsTo: $0) }
    }
  }

  /// Decode `data` once and make it the cached image for every key, replacing
  /// stale bitmaps of the same photo. Returns nil when the bytes do not decode.
  static func replaceImage(for data: Data, keys: [String]) async -> CGImage? {
    guard !Task.isCancelled else { return nil }
    guard let slot = try? await decodeSlots.lease(rankKey: keys.first, limit: decodeLimit)
    else { return nil }
    let decoded = await decodeOffPool(data)
    await slot.end()
    if let decoded { storeReplacing(decoded, keys: keys) }
    return decoded
  }

  /// What the cache now holds for `key`, else `image`: a decode that finished
  /// after a refresh replaced the entry must not put the old pixels back.
  public static func latest(_ image: CGImage, forKey key: String) -> CGImage {
    cache.object(forKey: key) ?? image
  }

  /// Convenience for the common `Data?` call site (bytes may still be
  /// loading): returns nil when `data` is nil, otherwise decodes as above.
  public static func image(for data: Data?, key: String) async -> CGImage? {
    guard let data else { return nil }
    return await image(for: data, key: key)
  }

  /// Synchronous, non-decoding, O(1) peek into the decoded-image cache. Returns
  /// a decoded image only when `key` was already decoded (e.g. the tile was on
  /// screen a moment ago and scrolled back); never decodes and never blocks.
  /// Lets a view render an already-decoded thumbnail on its very first frame
  /// instead of flashing a placeholder while `image(for:key:)` runs off-actor.
  public static func cachedImage(forKey key: String) -> CGImage? {
    cache.object(forKey: key)
  }

  /// Synchronous eager + downsampled decode. Exposed for tests and for the
  /// rare synchronous caller; production view code should use `image(for:)`
  /// so decodes are cached and moved off the main thread.
  ///
  /// The bitmap copy is what decodes the pixels. On iOS an eager thumbnail
  /// decodes the file once and the copy decodes it again (#6287), so a stored
  /// grid thumbnail that already has its final size and orientation skips the
  /// thumbnail step and is decoded once, by the copy.
  public static func decodeSync(_ data: Data) -> CGImage? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
    if isDisplayReady(source),
      let stored = CGImageSourceCreateImageAtIndex(
        source, 0, [kCGImageSourceShouldCache: false] as CFDictionary),
      let copy = displayReadyCopy(of: stored)
    {
      return copy
    }
    let options: [CFString: Any] = [
      // Always produce a thumbnail even when the source embeds none, and
      // cap its long edge — this is what downsamples large sources.
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceThumbnailMaxPixelSize: maxPixelSize,
      // Honour EXIF orientation so portrait thumbs aren't sideways.
      kCGImageSourceCreateThumbnailWithTransform: true,
      // Decode the pixels now (eager), not lazily at first draw.
      kCGImageSourceShouldCacheImmediately: true,
    ]
    guard let decoded = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    else { return nil }
    return displayReadyCopy(of: decoded) ?? decoded
  }

  private static func isDisplayReady(_ source: CGImageSource) -> Bool {
    guard let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
      let width = properties[kCGImagePropertyPixelWidth] as? Int,
      let height = properties[kCGImagePropertyPixelHeight] as? Int
    else { return false }
    let orientation = properties[kCGImagePropertyOrientation] as? Int ?? 1
    return max(width, height) <= maxPixelSize && orientation == 1
  }

  /// An eagerly decoded AVIF stays tied to its ImageIO reader, and Core
  /// Animation asks that reader for a GPU surface the first time the image is
  /// drawn: the whole file is decoded again on SwiftUI's prepare-image queue
  /// while the main thread waits for it inside the frame's commit (#6287).
  /// An 8-bit RGB copy in the image's own colour space leaves nothing to
  /// decode. Thumbnails with an alpha channel are stored premultiplied, the
  /// form Core Animation premultiplies them into anyway when it draws them, so
  /// the grid shows the same pixels. Deeper and float images are returned as
  /// they are, since narrowing them would lose precision.
  static func displayReadyCopy(of image: CGImage) -> CGImage? {
    let opaque = [.none, .noneSkipFirst, .noneSkipLast].contains(image.alphaInfo)
    let target: CGImageAlphaInfo = opaque ? .noneSkipFirst : .premultipliedFirst
    guard image.bitsPerComponent == 8, !image.bitmapInfo.contains(.floatComponents),
      image.alphaInfo != .alphaOnly,
      let space = image.colorSpace, space.model == .rgb,
      let context = CGContext(
        data: nil, width: image.width, height: image.height, bitsPerComponent: 8,
        bytesPerRow: 0, space: space,
        bitmapInfo: target.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
    else { return nil }
    context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    return context.makeImage()
  }

  /// Full-resolution decode for the Preview tier, off the main actor and
  /// cancellation-aware, so a superseded page (prev/next swipe) stops
  /// decoding. It runs outside the grid's places, as the one picture being
  /// looked at. Returns nil on a non-image or a cancelled caller.
  public static func decodeFull(_ data: Data) async -> CGImage? {
    (try? await BlockingWork.run { decodeFullSync(data) }) ?? nil
  }

  /// Decode `data` at **full resolution** (no downsample), eagerly. For the
  /// large single-image Preview tier, whose display-sized pixels (up to a few
  /// thousand px) must not be clamped to the grid's `maxPixelSize`. Eager
  /// (`kCGImageSourceShouldCacheImmediately`) so no pixel decode is deferred
  /// to draw time on the main thread — the same reason the thumbnail path is
  /// eager. Not memoized: previews are large and viewed one at a time, so a
  /// cache would only bloat memory. Prefer `decodeFull(_:)` from view code;
  /// this synchronous form is for callers that already run off-main.
  public static func decodeFullSync(_ data: Data) -> CGImage? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
    let options: [CFString: Any] = [
      kCGImageSourceShouldCacheImmediately: true
    ]
    return CGImageSourceCreateImageAtIndex(source, 0, options as CFDictionary)
  }
}
