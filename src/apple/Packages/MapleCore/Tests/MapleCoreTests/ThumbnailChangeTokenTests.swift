import XCTest

@testable import MapleCore
@testable import MapleFormats

/// A source's change token says when its thumbnail was replaced. It sits
/// beside the cached thumbnail and is no part of its key or file name.
final class ThumbnailChangeTokenTests: XCTestCase {
  private actor TokenSource: ImageSource {
    private let token = TokenBox()
    private(set) var thumbRequests = 0

    nonisolated func setToken(_ value: String?) { token.set(value) }
    nonisolated func thumbnailChangeToken(for ref: ImageRef) -> String? { token.value }

    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? {
      thumbRequests += 1
      return Data("thumbnail \(thumbRequests)".utf8)
    }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  private final class TokenBox: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: String?
    var value: String? { lock.withLock { stored } }
    func set(_ value: String?) { lock.withLock { stored = value } }
  }

  private func key() -> String { "token-\(UUID().uuidString)" }

  private func asset(_ key: String) -> AssetRef {
    AssetRef(
      displayName: "photo.dng", hintExtension: "dng", stableID: key,
      thumbnailProvenance: .remote(origin: "host.test"),
      bytesProvider: { throw CocoaError(.fileNoSuchFile) })
  }

  func testTheTokenIsNoPartOfTheKeyOrTheFileName() async {
    let plain = key()
    let tokened = key()
    defer { [plain, tokened].forEach(removeSourcelessThumbCacheFile) }
    let bytes = Data("same bytes".utf8)
    await ThumbnailDiskCache.shared.storeThumbnailData(bytes, forKey: plain)
    await ThumbnailDiskCache.shared.storeThumbnailData(bytes, forKey: tokened, token: "stamp-xyz")

    for stored in [plain, tokened] {
      let file = sourcelessThumbCacheFileURL(forKey: stored)
      XCTAssertEqual(try? Data(contentsOf: file), bytes, "the thumbnail's own file name has no token")
      XCTAssertFalse(file.lastPathComponent.contains("stamp-xyz"))
    }
    let withoutToken = await ThumbnailDiskCache.shared.thumbnailData(forKey: tokened)
    XCTAssertEqual(withoutToken, bytes, "the same key reads it with no token at all")
    XCTAssertEqual(ThumbnailDiskCache.shared.syncPeekData(forKey: tokened), bytes)
  }

  func testAMatchingTokenIsAHitAndADifferentOneIsAMiss() async {
    let stored = key()
    defer { removeSourcelessThumbCacheFile(forKey: stored) }
    let bytes = Data("fetched for one".utf8)
    await ThumbnailDiskCache.shared.storeThumbnailData(bytes, forKey: stored, token: "one")

    let same = await ThumbnailDiskCache.shared.thumbnailData(forKey: stored, currentToken: "one")
    let other = await ThumbnailDiskCache.shared.thumbnailData(forKey: stored, currentToken: "two")
    let unchecked = await ThumbnailDiskCache.shared.thumbnailData(forKey: stored, currentToken: nil)
    XCTAssertEqual(same, bytes)
    XCTAssertNil(other)
    XCTAssertEqual(unchecked, bytes, "a source with no token is never checked")
  }

  func testTheTokenSurvivesTheMemoryCacheBeingDropped() async {
    let stored = key()
    defer { removeSourcelessThumbCacheFile(forKey: stored) }
    await ThumbnailDiskCache.shared.storeThumbnailData(Data([1]), forKey: stored, token: "one")
    await ThumbnailDiskCache.shared.shrinkMemCache(to: 0)

    let other = await ThumbnailDiskCache.shared.thumbnailData(forKey: stored, currentToken: "two")
    XCTAssertNil(other, "the stamp beside the file still names the token")
  }

  func testAnEntryWithNoTokenTakesTheFirstOneItIsReadUnder() async {
    let stored = key()
    defer { removeSourcelessThumbCacheFile(forKey: stored) }
    let bytes = Data("cached before tokens".utf8)
    await ThumbnailDiskCache.shared.storeThumbnailData(bytes, forKey: stored)

    let first = await ThumbnailDiskCache.shared.thumbnailData(forKey: stored, currentToken: "one")
    await ThumbnailDiskCache.shared.shrinkMemCache(to: 0)
    let later = await ThumbnailDiskCache.shared.thumbnailData(forKey: stored, currentToken: "two")
    XCTAssertEqual(first, bytes)
    XCTAssertNil(later)
  }

  func testAdoptingTokensLeavesStampedAndMissingEntriesAlone() async {
    let bare = key()
    let stamped = key()
    let missing = key()
    defer { [bare, stamped, missing].forEach(removeSourcelessThumbCacheFile) }
    await ThumbnailDiskCache.shared.storeThumbnailData(Data([1]), forKey: bare)
    await ThumbnailDiskCache.shared.storeThumbnailData(Data([2]), forKey: stamped, token: "own")

    await ThumbnailDiskCache.shared.adoptChangeTokens([
      bare: "seeded", stamped: "seeded", missing: "seeded",
    ])
    await ThumbnailDiskCache.shared.shrinkMemCache(to: 0)

    let bareHit = await ThumbnailDiskCache.shared.thumbnailData(forKey: bare, currentToken: "seeded")
    let stampedHit = await ThumbnailDiskCache.shared.thumbnailData(
      forKey: stamped, currentToken: "own")
    XCTAssertNotNil(bareHit)
    XCTAssertNotNil(stampedHit, "a thumbnail that has its own token keeps it")
    XCTAssertFalse(
      FileManager.default.fileExists(
        atPath: sourcelessThumbCacheFileURL(forKey: missing).appendingPathExtension("token").path))
  }

  func testAChangedTokenFetchesTheThumbnailOnceMore() async {
    let stored = key()
    defer { removeSourcelessThumbCacheFile(forKey: stored) }
    let source = TokenSource()
    source.setToken("one")
    let loader = ThumbnailLoader()
    let photo = asset(stored)

    let first = await loader.load(for: photo, from: source)
    let again = await loader.load(for: photo, from: source)
    XCTAssertEqual(first, again)
    var requests = await source.thumbRequests
    XCTAssertEqual(requests, 1)

    source.setToken("two")
    let replaced = await loader.load(for: photo, from: source)
    _ = await loader.load(for: photo, from: source)
    requests = await source.thumbRequests
    XCTAssertEqual(requests, 2, "one refetch for the new token, then the cache again")
    XCTAssertNotEqual(replaced, first)
  }

  func testASourceWithNoTokenNeverRefetches() async {
    let stored = key()
    defer { removeSourcelessThumbCacheFile(forKey: stored) }
    let source = TokenSource()
    let loader = ThumbnailLoader()
    _ = await loader.load(for: asset(stored), from: source)
    _ = await loader.load(for: asset(stored), from: source)
    let requests = await source.thumbRequests
    XCTAssertEqual(requests, 1)
  }

  func testLocalSMBAndPhotosSourcesGiveNoToken() {
    let ref = ImageRef(id: "a", displayName: "a.dng")
    XCTAssertNil(FilesystemSource().thumbnailChangeToken(for: ref))
    XCTAssertNil(SMBSource().thumbnailChangeToken(for: ref))
    XCTAssertFalse(FilesystemSource().thumbnailsWaitOnNetwork)
    XCTAssertFalse(SMBSource().thumbnailsWaitOnNetwork)
  }
}
