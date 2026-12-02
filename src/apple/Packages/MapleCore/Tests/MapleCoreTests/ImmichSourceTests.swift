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

  func testAChangedThumbhashNamesThePhotoStaleOnce() {
    let freshness = ImmichThumbnailFreshness(root: root, server: URL(string: "https://immich.test")!)
    XCTAssertEqual(freshness.staleAssetIDs(listed: ["a": "one", "b": "two"]), [])
    XCTAssertEqual(freshness.staleAssetIDs(listed: ["a": "one", "b": "new"]), ["b"])
    XCTAssertEqual(freshness.staleAssetIDs(listed: ["b": "new"]), [])
  }

  func testAThumbnailReplacedInImmichLeavesTheThumbnailCache() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["fresh-a"] = .init(id: "fresh-a", thumbhash: "one") }
    let immich = source(server)
    _ = try await immich.images()
    await ThumbnailDiskCache.shared.storeThumbnailData(Data("old".utf8), forKey: "fresh-a")
    server.update { $0.assets["fresh-a"]?.thumbhash = "two" }
    _ = try await immich.images()
    let cached = await ThumbnailDiskCache.shared.thumbnailData(forKey: "fresh-a")
    XCTAssertNil(cached)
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
