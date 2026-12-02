import XCTest

@testable import MapleCore
@testable import MapleFormats
@testable import MapleSourceImmich

final class ImmichSourceTests: XCTestCase {
  private var root: URL!

  override func setUp() {
    root = FileManager.default.temporaryDirectory
      .appendingPathComponent("ImmichSourceTests-\(UUID().uuidString)", isDirectory: true)
  }

  override func tearDown() {
    try? FileManager.default.removeItem(at: root)
  }

  private func source(
    _ server: FakeImmichServer, scope: ImmichSource.Scope = .timeline,
    capacity: Int64 = 1024 * 1024
  ) -> ImmichSource {
    ImmichSource(
      server: server.baseURL, scope: scope, client: server.client(),
      originals: ImmichOriginalCache(root: root, capacityBytes: capacity),
      thumbhashRoot: root.appendingPathComponent("thumbhashes"))
  }

  private func immichAsset(_ id: String, on server: FakeImmichServer) -> AssetRef {
    let reference = ImmichAssetReference(server: server.baseURL)
    return AssetRef(
      displayName: "\(id).dng", hintExtension: "dng", stableID: id,
      thumbnailProvenance: reference.provenance, hostReference: reference,
      bytesProvider: { throw CocoaError(.fileNoSuchFile) })
  }

  private func thumbnailRequests(_ id: String, on server: FakeImmichServer) -> Int {
    server.read { $0.requests.filter { $0.path == "assets/\(id)/thumbnail" }.count }
  }

  func testAThumbnailReplacedInImmichIsFetchedAgainOnce() async throws {
    let id = "fresh-\(UUID().uuidString)"
    defer { removeSourcelessThumbCacheFile(forKey: id) }
    let server = FakeImmichServer()
    server.update { $0.assets[id] = .init(id: id, thumbhash: "one") }
    let immich = source(server)
    let asset = immichAsset(id, on: server)
    let loader = ThumbnailLoader()

    _ = try await immich.images()
    XCTAssertEqual(immich.thumbnailChangeToken(for: ImageRef(id: id, displayName: "a")), "one")
    let first = await loader.load(for: asset, from: immich)
    _ = await loader.load(for: asset, from: immich)
    XCTAssertNotNil(first)
    XCTAssertEqual(thumbnailRequests(id, on: server), 1, "a current thumbnail is read from the cache")

    server.update { $0.assets[id]?.thumbhash = "two" }
    _ = try await immich.images()
    _ = await loader.load(for: asset, from: immich)
    _ = await loader.load(for: asset, from: immich)
    XCTAssertEqual(thumbnailRequests(id, on: server), 2, "a replaced thumbnail is fetched once more")
  }

  func testThumbnailsCachedUnderTheOldTableGetItsThumbhashesAndTheTableIsRetired() async throws {
    let kept = "kept-\(UUID().uuidString)"
    let replaced = "replaced-\(UUID().uuidString)"
    defer { [kept, replaced].forEach(removeSourcelessThumbCacheFile) }
    let server = FakeImmichServer()
    server.update {
      $0.assets[kept] = .init(id: kept, thumbhash: "one")
      $0.assets[replaced] = .init(id: replaced, thumbhash: "two")
    }
    let table = ImmichRecordedThumbhashes(
      root: root.appendingPathComponent("thumbhashes"), server: server.baseURL)
    try FileManager.default.createDirectory(
      at: table.fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    try JSONEncoder().encode([kept: "one", replaced: "one"]).write(to: table.fileURL)
    let cached = Data("cached by the earlier build".utf8)
    await ThumbnailDiskCache.shared.storeThumbnailData(cached, forKey: kept)
    await ThumbnailDiskCache.shared.storeThumbnailData(cached, forKey: replaced)

    _ = try await source(server).images()

    let keptHit = await ThumbnailDiskCache.shared.thumbnailData(forKey: kept, currentToken: "one")
    let replacedHit = await ThumbnailDiskCache.shared.thumbnailData(
      forKey: replaced, currentToken: "two")
    XCTAssertEqual(keptHit, cached, "an unchanged thumbnail is not fetched again")
    XCTAssertNil(replacedHit, "one Immich replaced while the old build was not running is a miss")
    XCTAssertFalse(FileManager.default.fileExists(atPath: table.fileURL.path))
  }

  func testACachedThumbnailTheOldTableDoesNotCoverIsTakenAsCurrent() async throws {
    let id = "uncovered-\(UUID().uuidString)"
    defer { removeSourcelessThumbCacheFile(forKey: id) }
    let server = FakeImmichServer()
    server.update { $0.assets[id] = .init(id: id, thumbhash: "one") }
    let cached = Data("cached with no record".utf8)
    await ThumbnailDiskCache.shared.storeThumbnailData(cached, forKey: id)
    let immich = source(server)
    _ = try await immich.images()

    let loaded = await ThumbnailLoader().load(for: immichAsset(id, on: server), from: immich)
    XCTAssertEqual(loaded, cached)
    XCTAssertEqual(thumbnailRequests(id, on: server), 0)
    let later = await ThumbnailDiskCache.shared.thumbnailData(forKey: id, currentToken: "two")
    XCTAssertNil(later, "it took the token it was first read under")
  }

  func testAListedPhotoCarriesTheRemoteProvenanceAndItsServer() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let immich = source(server)
    let browse = await BrowseViewModel()
    await browse.loadSource(immich)
    let listed = await browse.assets
    let asset = try XCTUnwrap(listed.first)
    XCTAssertEqual(asset.thumbnailProvenance, .remote(origin: server.baseURL.absoluteString))
    XCTAssertEqual(
      asset.hostReference as? ImmichAssetReference, ImmichAssetReference(server: server.baseURL))
    XCTAssertEqual(asset.immichServer, server.baseURL)
  }

  func testAThumbnailCachedUnderTheAssetIDIsStillFoundForARemoteAsset() async {
    let id = "kept-\(UUID().uuidString)"
    let cached = Data("cached before the provenance moved".utf8)
    await ThumbnailDiskCache.shared.storeThumbnailData(cached, forKey: id)
    let reference = ImmichAssetReference(server: URL(string: "https://immich.test")!)
    let asset = AssetRef(
      displayName: "photo.dng", hintExtension: "dng", stableID: id,
      thumbnailProvenance: reference.provenance, hostReference: reference,
      bytesProvider: { throw CocoaError(.fileNoSuchFile) })
    XCTAssertEqual(asset.sourcelessThumbnailKey, id)
    let loaded = await ThumbnailLoader.shared.load(for: asset, from: nil)
    XCTAssertEqual(loaded, cached)
    await ThumbnailDiskCache.shared.removeThumbnail(forKey: id)
  }

  func testListsEveryPageOfPhotosOnly() async throws {
    let server = FakeImmichServer()
    server.update {
      $0.pageSize = 2
      for id in ["a", "b", "c", "d"] { $0.assets[id] = .init(id: id) }
      $0.assets["video"] = .init(id: "video", type: "VIDEO")
      $0.assets["gone"] = .init(id: "gone", isTrashed: true)
    }
    let refs = try await source(server).images()
    XCTAssertEqual(refs.map(\.id).sorted(), ["a", "b", "c", "d"])
    XCTAssertEqual(server.requests("POST", "search/metadata").count, 3)
  }

  func testAnAlbumListsOnlyItsPhotos() async throws {
    let server = FakeImmichServer()
    server.update {
      $0.assets["a"] = .init(id: "a", albums: ["trip"])
      $0.assets["b"] = .init(id: "b")
    }
    let refs = try await source(server, scope: .album(id: "trip")).images()
    XCTAssertEqual(refs.map(\.id), ["a"])
  }

  func testThumbnailsComeFromImmich() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let immich = source(server)
    let listed = try await immich.images()
    let ref = try XCTUnwrap(listed.first)
    let thumb = try await immich.thumb(for: ref)
    XCTAssertEqual(thumb.map { String(decoding: $0, as: UTF8.self) }, "thumbnail-a")
  }

  func testTheOriginalIsDownloadedOnce() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a", original: Data("RAW".utf8)) }
    let immich = source(server)
    let listed = try await immich.images()
    let ref = try XCTUnwrap(listed.first)
    async let first = immich.rawBytes(for: ref)
    async let second = immich.rawBytes(for: ref)
    let (one, two) = try await (first, second)
    XCTAssertEqual(one, Data("RAW".utf8))
    XCTAssertEqual(two, one)
    _ = try await immich.rawBytes(for: ref)
    XCTAssertEqual(server.requests("GET", "assets/a/original").count, 1)
  }

  func testTheLeastRecentlyOpenedOriginalIsEvictedPastTheCap() async throws {
    let server = FakeImmichServer()
    server.update {
      $0.assets["a"] = .init(id: "a", original: Data(count: 600))
      $0.assets["b"] = .init(id: "b", original: Data(count: 600))
    }
    let immich = source(server, capacity: 1000)
    let refs = try await immich.images()
    let a = try await immich.originalFile(for: refs[0])
    let b = try await immich.originalFile(for: refs[1])
    XCTAssertFalse(FileManager.default.fileExists(atPath: a.path))
    XCTAssertTrue(FileManager.default.fileExists(atPath: b.path))
  }
}
