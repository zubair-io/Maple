// The decoded-thumbnail byte budget that never evicts a shown tile (#6464, A38).

import CoreGraphics
import XCTest

@testable import MapleCore
@testable import MapleFormats
@testable import MapleRender

final class PinnedImageCacheTests: XCTestCase {
  private final class Pins: @unchecked Sendable {
    private let lock = NSLock()
    private var keys: Set<String> = []
    func set(_ new: Set<String>) { lock.withLock { keys = new } }
    func contains(_ key: String) -> Bool { lock.withLock { keys.contains(key) } }
  }

  /// A 16×16 BGRA bitmap: 1,024 bytes.
  private func tile() -> CGImage {
    let context = CGContext(
      data: nil, width: 16, height: 16, bitsPerComponent: 8, bytesPerRow: 64,
      space: CGColorSpaceCreateDeviceRGB(),
      bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)!
    return context.makeImage()!
  }

  func test_evictsLeastRecentlyUsedFirst() {
    let cache = PinnedImageCache(limitBytes: 3 * 1024) { _ in false }
    for key in ["a", "b", "c"] { cache.set(tile(), forKey: key) }
    XCTAssertNotNil(cache.object(forKey: "a"))
    cache.set(tile(), forKey: "d")
    XCTAssertNil(cache.object(forKey: "b"))
    XCTAssertNotNil(cache.object(forKey: "a"))
    XCTAssertEqual(cache.usedBytes, 3 * 1024)
  }

  func test_neverEvictsShownTilesAndStaysOverBudgetInstead() {
    let pins = Pins()
    pins.set(["a", "b", "c"])
    let cache = PinnedImageCache(limitBytes: 2 * 1024) { pins.contains($0) }
    for key in ["a", "b", "c"] { cache.set(tile(), forKey: key) }
    XCTAssertEqual(cache.count, 3)
    XCTAssertEqual(cache.usedBytes, 3 * 1024)

    cache.set(tile(), forKey: "x")
    XCTAssertNil(cache.object(forKey: "x"))
    XCTAssertEqual(cache.count, 3)

    pins.set(["c"])
    cache.trim(to: 2 * 1024)
    XCTAssertEqual(cache.count, 2)
    XCTAssertNotNil(cache.object(forKey: "c"))
  }

  func test_memoryPressureKeepsOnlyShownTiles() {
    let pins = Pins()
    pins.set(["b"])
    let cache = PinnedImageCache(limitBytes: 64 * 1024) { pins.contains($0) }
    for key in ["a", "b", "c"] { cache.set(tile(), forKey: key) }
    cache.trim(to: 0)
    XCTAssertEqual(cache.count, 1)
    XCTAssertNotNil(cache.object(forKey: "b"))
  }

  func test_replacingAnEntryCountsItsBytesOnce() {
    let cache = PinnedImageCache(limitBytes: 64 * 1024) { _ in false }
    cache.set(tile(), forKey: "a")
    cache.set(tile(), forKey: "a")
    XCTAssertEqual(cache.usedBytes, 1024)
    cache.remove(forKey: "a")
    XCTAssertEqual(cache.usedBytes, 0)
  }

  func test_finalBitmapRetiresTheCameraSeed() {
    let key = "pinned-cache-test-\(UUID().uuidString)"
    _ = ThumbnailDecoder.storeUnlessCached(tile(), forKey: "camera:" + key)
    XCTAssertNotNil(ThumbnailDecoder.cachedImage(forKey: "camera:" + key))
    _ = ThumbnailDecoder.storeUnlessCached(tile(), forKey: key)
    XCTAssertNil(ThumbnailDecoder.cachedImage(forKey: "camera:" + key))
    XCTAssertNotNil(ThumbnailDecoder.cachedImage(forKey: key))
    ThumbnailDecoder.removeImages(forKeys: [key])
  }

  func test_aShownPhotosNewRevisionRetiresItsOlderPinnedRevisions() {
    let id = "pinned-cache-revisions-\(UUID().uuidString)"
    let view = UUID()
    ThumbnailWantedSet.shared.publish([.init(id: id, path: nil)], for: view)
    defer { ThumbnailWantedSet.shared.drop(view: view) }
    _ = ThumbnailDecoder.storeUnlessCached(tile(), forKey: id + ":developed:1")
    _ = ThumbnailDecoder.storeUnlessCached(tile(), forKey: id + ":developed:2")
    XCTAssertNil(ThumbnailDecoder.cachedImage(forKey: id + ":developed:1"))
    XCTAssertNotNil(ThumbnailDecoder.cachedImage(forKey: id + ":developed:2"))

    ThumbnailDecoder.storeReplacing(tile(), keys: [id + ":developed:3", id + ":developed:3:source:x"])
    XCTAssertNil(ThumbnailDecoder.cachedImage(forKey: id + ":developed:2"))
    XCTAssertNotNil(ThumbnailDecoder.cachedImage(forKey: id + ":developed:3"))
    XCTAssertNotNil(ThumbnailDecoder.cachedImage(forKey: id + ":developed:3:source:x"))
    ThumbnailDecoder.removeImages(forKeys: [id + ":developed:3", id + ":developed:3:source:x"])
  }

  func test_recencyStoreRemovesOldestAllowedEntry() {
    var store = RecencyOrderedStore<String, Int>(capacity: 10)
    for (index, key) in ["a", "b", "c"].enumerated() { store.set(index, for: key) }
    let removed = store.removeOldest { $0 != "a" }
    XCTAssertEqual(removed?.key, "b")
    XCTAssertEqual(removed?.value, 1)
    XCTAssertEqual(store.keysOldestFirst, ["a", "c"])
    XCTAssertNil(store.removeOldest { _ in false })
  }
}
