import XCTest

@testable import MapleCore
@testable import MapleEditModel
@testable import MapleFormats
@testable import MapleSourceImmich
@testable import MapleSources
@testable import MapleRender

/// Round-trips real XMP files in a temp folder against the fake server (#6259).
final class ImmichSidecarSyncTests: XCTestCase {
  private var root: URL!

  override func setUp() {
    root = FileManager.default.temporaryDirectory
      .appendingPathComponent("ImmichSidecarSyncTests-\(UUID().uuidString)", isDirectory: true)
  }

  override func tearDown() {
    try? FileManager.default.removeItem(at: root)
  }

  private func store(_ server: FakeImmichServer, _ assetID: String = "a", listedRating: Int?? = nil)
    -> ImmichSidecarStore
  {
    ImmichSidecarStore(
      server: server.baseURL, assetID: assetID, client: server.client(), root: root,
      listedRating: listedRating)
  }

  private func localXML(_ server: FakeImmichServer, _ assetID: String = "a") -> String? {
    try? String(
      contentsOf: ImmichSidecarStore.sidecarURL(server: server.baseURL, assetID: assetID, root: root),
      encoding: .utf8)
  }

  private func remote(_ server: FakeImmichServer, _ assetID: String = "a") -> [String: String]? {
    server.read { $0.metadata[assetID]?[ImmichEditSync.metadataKey]?.value }
  }

  func testASaveReachesImmichWithTheRating() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let editor = store(server)
    _ = try await editor.loadIfPresent()
    var model = AdjustmentModel.default
    model.exposure = 1.25
    try await editor.writeConfirmed(model: model, culling: CullingState(stars: 4))

    let sent = try XCTUnwrap(remote(server))
    XCTAssertEqual(sent["xmp"], localXML(server))
    XCTAssertEqual(sent["rating"], "4")
    XCTAssertEqual(server.read { $0.assets["a"]?.rating }, 4)
  }

  func testAnotherDeviceSeesTheEditsSavedInImmich() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let firstRoot = root.appendingPathComponent("first")
    let first = ImmichSidecarStore(
      server: server.baseURL, assetID: "a", client: server.client(), root: firstRoot)
    _ = try await first.loadIfPresent()
    var model = AdjustmentModel.default
    model.exposure = -0.5
    try await first.writeConfirmed(model: model, culling: CullingState(stars: 2))

    let loaded = try await store(server).loadIfPresent()
    XCTAssertEqual(loaded?.0.exposure, -0.5)
    XCTAssertEqual(loaded?.1.stars, 2)
  }

  func testAPhotoRatedOnlyInImmichOpensWithThatRating() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a", rating: 3) }
    let loaded = try await store(server).loadIfPresent()
    XCTAssertEqual(loaded?.1.stars, 3)
    XCTAssertTrue(server.requests("PUT", "assets/a").isEmpty)
  }

  func testTheListedRatingSavesALookup() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a", rating: 5) }
    let loaded = try await store(server, listedRating: .some(5)).loadIfPresent()
    XCTAssertEqual(loaded?.1.stars, 5)
    XCTAssertTrue(server.requests("GET", "assets/a").isEmpty)
  }

  func testAnUnratedNeverEditedPhotoHasNoSidecar() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let loaded = try await store(server).loadIfPresent()
    XCTAssertNil(loaded)
    XCTAssertNil(localXML(server))
  }

  func testARatingChangedInImmichAfterMapleSentOneWins() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let first = store(server)
    _ = try await first.loadIfPresent()
    var model = AdjustmentModel.default
    model.exposure = 0.75
    try await first.writeConfirmed(model: model, culling: CullingState(stars: 2))
    server.update { $0.assets["a"]?.rating = 5 }

    let reopened = store(server)
    let loaded = try await reopened.loadIfPresent()
    await reopened.flush()
    XCTAssertEqual(loaded?.1.stars, 5)
    XCTAssertEqual(loaded?.0.exposure, 0.75)
    XCTAssertEqual(remote(server)?["rating"], "5")
  }

  func testARejectIsMinusOneInImmichAndComesBackAsAReject() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let editor = store(server)
    _ = try await editor.loadIfPresent()
    try await editor.writeConfirmed(model: .default, culling: CullingState(stars: 3, flag: .reject))
    XCTAssertEqual(server.read { $0.assets["a"]?.rating }, -1)

    let seeded = FakeImmichServer()
    seeded.update { $0.assets["b"] = .init(id: "b", rating: -1) }
    let loaded = try await store(seeded, "b").loadIfPresent()
    XCTAssertEqual(loaded?.1.flag, .reject)
  }

  func testAnUnchangedRatingIsNotSentAgain() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let editor = store(server)
    _ = try await editor.loadIfPresent()
    var model = AdjustmentModel.default
    try await editor.writeConfirmed(model: model, culling: CullingState(stars: 4))
    model.exposure = 0.3
    try await editor.writeConfirmed(model: model, culling: CullingState(stars: 4))
    XCTAssertEqual(server.requests("PUT", "assets/a/metadata").count, 2)
    XCTAssertEqual(server.requests("PUT", "assets/a").count, 1)
  }

  func testOfflineSavesStayLocalWithoutAnErrorAndGoUpLater() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let online = store(server)
    _ = try await online.loadIfPresent()
    try await online.writeConfirmed(model: .default, culling: CullingState(stars: 1))

    server.update { $0.offline = true }
    let editor = store(server)
    let errors = await editor.errors()
    _ = try await editor.loadIfPresent()
    try await editor.writeConfirmed(model: .default, culling: CullingState(stars: 3))
    XCTAssertEqual(remote(server)?["rating"], "1")

    server.update { $0.offline = false }
    let reopened = store(server)
    _ = try await reopened.loadIfPresent()
    await reopened.flush()
    XCTAssertEqual(remote(server)?["xmp"], localXML(server))
    XCTAssertEqual(remote(server)?["rating"], "3")
    XCTAssertEqual(server.read { $0.assets["a"]?.rating }, 3)

    let collected = Task { () -> Int in
      var count = 0
      for await _ in errors { count += 1 }
      return count
    }
    try await Task.sleep(for: .milliseconds(50))
    collected.cancel()
    let errorCount = await collected.value
    XCTAssertEqual(errorCount, 0)
  }

  func testWithNoLocalCopyAFailedPullFailsTheLoadAndALaterLoadRetries() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let other = ImmichSidecarStore(
      server: server.baseURL, assetID: "a", client: server.client(),
      root: root.appendingPathComponent("other"))
    _ = try await other.loadIfPresent()
    var model = AdjustmentModel.default
    model.exposure = 2
    try await other.writeConfirmed(model: model, culling: CullingState())

    server.update { $0.offline = true }
    let editor = store(server)
    do {
      _ = try await editor.loadIfPresent()
      XCTFail("expected the offline first load to fail")
    } catch {
      XCTAssertTrue(error is URLError)
    }
    server.update { $0.offline = false }
    let loaded = try await editor.loadIfPresent()
    XCTAssertEqual(loaded?.0.exposure, 2)
  }

  func testAClearedRatingSavedOfflineIsClearedInImmich() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let online = store(server)
    _ = try await online.loadIfPresent()
    try await online.writeConfirmed(model: .default, culling: CullingState(stars: 4))

    server.update { $0.offline = true }
    let offline = store(server)
    _ = try await offline.loadIfPresent()
    try await offline.writeConfirmed(model: .default, culling: CullingState())

    server.update { $0.offline = false }
    let reopened = store(server)
    _ = try await reopened.loadIfPresent()
    await reopened.flush()
    XCTAssertNil(server.read { $0.assets["a"]?.rating })
    XCTAssertEqual(remote(server)?["rating"], "none")
  }

  func testRatingMapping() {
    XCTAssertEqual(ImmichRating.immich(from: CullingState(stars: 0)), nil)
    XCTAssertEqual(ImmichRating.immich(from: CullingState(stars: 5, flag: .pick)), 5)
    XCTAssertEqual(ImmichRating.immich(from: CullingState(stars: 2, flag: .reject)), -1)
    XCTAssertEqual(ImmichRating.applying(-1, to: CullingState(stars: 4)).flag, .reject)
    XCTAssertEqual(ImmichRating.applying(nil, to: CullingState(stars: 4, flag: .reject)).flag, .none)
    XCTAssertEqual(ImmichRating.applying(3, to: CullingState(flag: .pick)).flag, .pick)
  }

  func testSendBackStacksTheJPEGOnTheOriginalInItsAlbums() async throws {
    let server = FakeImmichServer()
    server.update {
      $0.albums = ["trip": "Trip", "best": "Best"]
      $0.assets["a"] = .init(id: "a", albums: ["trip", "best"])
    }
    let jpeg = try writeJPEG()

    let uploaded = try await ImmichSendBack.send(
      jpeg: jpeg, fileName: "IMG_0001.jpg", originalAssetID: "a", culling: CullingState(stars: 4),
      client: server.client())

    XCTAssertEqual(server.read { $0.stacks }, [[uploaded.id, "a"]])
    XCTAssertEqual(Set(server.read { $0.assets[uploaded.id]?.albums ?? [] }), ["trip", "best"])
    XCTAssertEqual(server.read { $0.uploads.first?.fileName }, "IMG_0001.jpg")
    XCTAssertEqual(server.read { $0.uploads.first?.sidecar }, ImmichRating.seedSidecar(rating: 4))
  }

  func testSendBackCarriesTheExportedVersionsRatingNotThePrimarySidecars() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let editor = store(server)
    _ = try await editor.loadIfPresent()
    try await editor.writeConfirmed(model: .default, culling: CullingState(stars: 2, flag: .reject))

    _ = try await ImmichSendBack.send(
      jpeg: try writeJPEG(), fileName: "IMG_0001.jpg", originalAssetID: "a",
      culling: CullingState(stars: 5, flag: .pick), client: server.client())
    XCTAssertEqual(server.read { $0.uploads.first?.sidecar }, ImmichRating.seedSidecar(rating: 5))

    _ = try await ImmichSendBack.send(
      jpeg: try writeJPEG(), fileName: "IMG_0001.jpg", originalAssetID: "a",
      culling: CullingState(), client: server.client())
    XCTAssertEqual(server.read { $0.uploads.last?.sidecar }, .some(nil))
  }

  private func writeJPEG() throws -> URL {
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    let jpeg = root.appendingPathComponent("IMG_0001.jpg")
    try Data([0xFF, 0xD8, 0xFF, 0xD9]).write(to: jpeg)
    return jpeg
  }

  func testSendBackNeedsUploadPermissions() async throws {
    let server = FakeImmichServer()
    server.update {
      $0.permissions = ImmichClient.browsePermissions
      $0.assets["a"] = .init(id: "a")
    }
    await XCTAssertThrowsImmich(
      try await ImmichSendBack.send(
        jpeg: root.appendingPathComponent("missing.jpg"), fileName: "x.jpg", originalAssetID: "a",
        culling: CullingState(), client: server.client()),
      .missingPermissions(ImmichClient.sendBackPermissions))
    XCTAssertTrue(server.read { $0.uploads.isEmpty })
  }
}

extension ImmichSidecarSyncTests {
  func testClosingAnUnchangedPhotoDoesNotOverwriteAnotherDevicesSave() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let editor = store(server)
    _ = try await editor.loadIfPresent()
    try await editor.writeConfirmed(model: .default, culling: CullingState(stars: 2))

    let reopened = store(server)
    _ = try await reopened.loadIfPresent()
    let uploadsBefore = server.requests("PUT", "assets/a/metadata").count
    await reopened.flush()
    XCTAssertEqual(server.requests("PUT", "assets/a/metadata").count, uploadsBefore)
  }

  func testTheRatingReachesImmichBeforeTheMetadataRecordsIt() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let editor = store(server)
    _ = try await editor.loadIfPresent()
    try await editor.writeConfirmed(model: .default, culling: CullingState(stars: 4))
    let writes = server.read { $0.requests.filter { $0.method == "PUT" }.map(\.path) }
    XCTAssertEqual(writes, ["assets/a", "assets/a/metadata"])
  }
}

extension ImmichSidecarSyncTests {
  func testASeededRatingFollowsALaterChangeInImmich() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a", rating: 3) }
    let first = store(server)
    _ = try await first.loadIfPresent()
    await first.flush()
    server.update { $0.assets["a"]?.rating = 5 }

    let reopened = store(server)
    let loaded = try await reopened.loadIfPresent()
    await reopened.flush()
    XCTAssertEqual(loaded?.1.stars, 5)
    XCTAssertEqual(server.read { $0.assets["a"]?.rating }, 5)
    XCTAssertTrue(server.requests("PUT", "assets/a/metadata").isEmpty)
  }

  func testASeededRatingClearedInImmichIsClearedForTheNextOpen() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a", rating: 3) }
    let first = store(server)
    _ = try await first.loadIfPresent()
    await first.flush()
    server.update { $0.assets["a"]?.rating = nil }

    let reopened = store(server)
    let loaded = try await reopened.loadIfPresent()
    await reopened.flush()
    XCTAssertEqual(loaded?.1.stars ?? 0, 0)
    XCTAssertNil(server.read { $0.assets["a"]?.rating })
    XCTAssertTrue(server.requests("PUT", "assets/a").isEmpty)
    XCTAssertTrue(server.requests("PUT", "assets/a/metadata").isEmpty)
  }

  func testOverlappingFirstReadsBothSeeTheCopyFromImmich() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let other = ImmichSidecarStore(
      server: server.baseURL, assetID: "a", client: server.client(),
      root: root.appendingPathComponent("other"))
    _ = try await other.loadIfPresent()
    var model = AdjustmentModel.default
    model.exposure = 1.5
    try await other.writeConfirmed(model: model, culling: CullingState())

    let editor = store(server)
    async let first = editor.loadIfPresent()
    async let second = editor.loadIfPresent()
    let (one, two) = try await (first, second)
    XCTAssertEqual(one?.0.exposure, 1.5)
    XCTAssertEqual(two?.0.exposure, 1.5)
  }
}

extension ImmichSidecarSyncTests {
  @MainActor
  func testARatingOnlySeedAuthorsNoDevelopSettingsUntilEdited() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a", rating: 4) }
    let editor = store(server)
    let opened = try await editor.loadIfPresent()
    let loaded = try XCTUnwrap(opened)
    XCTAssertEqual(loaded.1.stars, 4)
    let authored = await EditSession.authoredModel(loaded.0, from: editor)
    XCTAssertNil(authored)

    var model = loaded.0
    model.exposure = 0.5
    try await editor.writeConfirmed(model: model, culling: loaded.1)
    let edited = await EditSession.authoredModel(model, from: editor)
    XCTAssertEqual(edited?.exposure, 0.5)
  }

  func testSendingAgainKeepsTheEarlierExportInTheStack() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let jpeg = try writeJPEG()
    let send = {
      try await ImmichSendBack.send(
        jpeg: jpeg, fileName: "IMG_0001.jpg", originalAssetID: "a", culling: CullingState(),
        client: server.client())
    }
    let first = try await send()
    let second = try await send()
    XCTAssertEqual(server.read { $0.stacks }, [[second.id, first.id, "a"]])
  }

  func testReconnectingAfterAnOfflineOpenTakesTheNewerEditFromAnotherDevice() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let other = ImmichSidecarStore(
      server: server.baseURL, assetID: "a", client: server.client(),
      root: root.appendingPathComponent("other"))
    _ = try await other.loadIfPresent()
    var model = AdjustmentModel.default
    model.exposure = 1
    try await other.writeConfirmed(model: model, culling: CullingState())
    _ = try await store(server).loadIfPresent()
    try await Task.sleep(for: .milliseconds(20))
    model.exposure = 2
    try await other.writeConfirmed(model: model, culling: CullingState())

    server.update { $0.offline = true }
    let editor = store(server)
    let adoptions = await editor.reconciliations()
    let opened = try await editor.loadIfPresent()
    XCTAssertEqual(opened?.0.exposure, 1)
    server.update { $0.offline = false }
    await editor.flush()

    let kept = try XCTUnwrap(remote(server)?["xmp"])
    XCTAssertEqual(try XMPParser.parse(data: Data(kept.utf8)).0.exposure, 2)
    XCTAssertEqual(localXML(server), kept)
    var adopted = adoptions.makeAsyncIterator()
    let shown = await adopted.next()
    XCTAssertEqual(shown?.xml, kept, "the open editor is offered the newer edit")
    XCTAssertEqual(shown?.model.exposure, 1, "against the edit it still shows")
  }

  func testReturningToThePrimaryKeepsTheImmichStore() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let editor = store(server)
    _ = try await editor.loadIfPresent()
    try await editor.writeConfirmed(model: .default, culling: CullingState(stars: 3))
    let binding = try await editor.bindWorkflowVariant(WorkflowContract.primaryVariantID)
    XCTAssertTrue((binding.writer as? ImmichSidecarStore) === editor)
  }

  func testAnEditMadeAfterAnOfflineOpenGoesUpOnReconnect() async throws {
    let server = FakeImmichServer()
    server.update { $0.assets["a"] = .init(id: "a") }
    let online = store(server)
    _ = try await online.loadIfPresent()
    try await online.writeConfirmed(model: .default, culling: CullingState(stars: 1))

    server.update { $0.offline = true }
    let editor = store(server)
    _ = try await editor.loadIfPresent()
    server.update { $0.offline = false }
    try await editor.writeConfirmed(model: .default, culling: CullingState(stars: 5))
    XCTAssertEqual(remote(server)?["rating"], "5")
    XCTAssertEqual(remote(server)?["xmp"], localXML(server))
  }
}
