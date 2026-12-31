// BatchMetadataHostTests — photos the host app reads and writes: a photo that
// cannot be read or written is named and can be tried again, and an open
// photo keeps its own edits.

import XCTest

@testable import MapleCore
@testable import MapleLibrary
@testable import MapleRender

@MainActor
final class BatchMetadataHostTests: EditorTestCase {
  private struct Offline: LocalizedError {
    var errorDescription: String? { "The server can't be reached." }
  }

  /// The host's own copy of each photo's sidecar.
  private actor Library {
    var sidecars: [String: String]
    var offline: Set<String> = []
    private(set) var writes: [[String]] = []

    init(_ sidecars: [String: String]) { self.sidecars = sidecars }

    func setOffline(_ names: Set<String>) { offline = names }

    func read(_ name: String) throws -> String? {
      if offline.contains(name) { throw Offline() }
      return sidecars[name]
    }

    func write(_ photos: [AssetRef], title: String?) -> [AssetRef.ID: any Error] {
      writes.append(photos.map(\.displayName))
      var failures: [AssetRef.ID: any Error] = [:]
      for photo in photos {
        if offline.contains(photo.displayName) {
          failures[photo.id] = Offline()
        } else {
          sidecars[photo.displayName] = title
        }
      }
      return failures
    }
  }

  private actor SessionStore: SidecarStoreProtocol {
    var saved: (AdjustmentModel, CullingState)
    private(set) var saves = 0
    private var saveFails: Bool

    init(_ model: AdjustmentModel, _ culling: CullingState, saveFails: Bool = false) {
      saved = (model, culling)
      self.saveFails = saveFails
    }

    func load() -> (AdjustmentModel, CullingState) { saved }
    func loadIfPresent() -> (AdjustmentModel, CullingState)? { saved }
    func update(model: AdjustmentModel, culling: CullingState) {}
    func flush() {}
    func writeConfirmed(model: AdjustmentModel, culling: CullingState) throws {
      if saveFails { throw Offline() }
      saved = (model, culling)
      saves += 1
    }
    func errors() -> AsyncStream<Error> { AsyncStream { $0.finish() } }
  }

  private func photo(_ name: String) -> AssetRef {
    AssetRef(
      displayName: name, hintExtension: "dng", stableID: "host:\(name)",
      bytesProvider: { throw Offline() })
  }

  private func host(_ library: Library) -> BatchMetadataHost {
    BatchMetadataHost(
      handles: { $0.stableID?.hasPrefix("host:") == true },
      readSidecar: { try await library.read($0.displayName) },
      write: { await library.write($0, title: $1.title) })
  }

  private func sidecar(city: String, stars: Int) -> String {
    var metadata = XmpMetadata()
    metadata.city = city
    return XMPSerializer.serialize(
      model: .default, culling: CullingState(stars: stars), metadata: metadata,
      passthrough: .empty)
  }

  func testReadsHostPhotosAndShowsWhatDiffersAsMixed() async {
    let library = Library([
      "a.dng": sidecar(city: "Oslo", stars: 3), "b.dng": sidecar(city: "Bergen", stars: 3),
    ])
    let vm = BatchMetadataViewModel(
      assets: [photo("a.dng"), photo("b.dng")], sessions: [:], host: host(library))
    await vm.loadExistingMetadata()

    XCTAssertTrue(vm.unread.isEmpty)
    XCTAssertTrue(vm.mixedFields.contains(.city))
    XCTAssertFalse(vm.mixedFields.contains(.rating))
    XCTAssertEqual(vm.commonStars, 3)
  }

  func testPhotoWithoutSidecarReadsAsEmptyNotAsFailed() async {
    let vm = BatchMetadataViewModel(
      assets: [photo("new.dng")], sessions: [:], host: host(Library([:])))
    await vm.loadExistingMetadata()
    XCTAssertTrue(vm.unread.isEmpty)
    XCTAssertTrue(vm.mixedFields.isEmpty)
  }

  func testUnreadPhotoIsNamedAndCanBeReadAgain() async {
    let library = Library([
      "a.dng": sidecar(city: "Oslo", stars: 1), "b.dng": sidecar(city: "Bergen", stars: 2),
    ])
    await library.setOffline(["b.dng"])
    let vm = BatchMetadataViewModel(
      assets: [photo("a.dng"), photo("b.dng")], sessions: [:], host: host(library))
    await vm.loadExistingMetadata()
    XCTAssertEqual(vm.unread.map(\.asset.displayName), ["b.dng"])
    XCTAssertEqual(
      BatchMetadataFailure.summary(vm.unread), "b.dng: The server can't be reached.")

    await library.setOffline([])
    await vm.loadExistingMetadata()
    XCTAssertTrue(vm.unread.isEmpty)
    XCTAssertTrue(vm.mixedFields.contains(.city))
  }

  func testLeavingUnreadPhotosOutWritesOnlyTheOthers() async throws {
    let library = Library([:])
    await library.setOffline(["b.dng"])
    let vm = BatchMetadataViewModel(
      assets: [photo("a.dng"), photo("b.dng")], sessions: [:], host: host(library))
    await vm.loadExistingMetadata()
    vm.leaveOutUnread()
    vm.touchedMetadata.title = "Harbor"
    try await vm.apply()
    let writes = await library.writes
    XCTAssertEqual(writes, [["a.dng"]])
  }

  func testFailedPhotoIsNamedAndRetriedAlone() async throws {
    let library = Library([:])
    let vm = BatchMetadataViewModel(
      assets: [photo("a.dng"), photo("b.dng"), photo("c.dng")], sessions: [:],
      host: host(library))
    await vm.loadExistingMetadata()
    vm.touchedMetadata.title = "Harbor"
    await library.setOffline(["b.dng"])
    do {
      try await vm.apply()
      XCTFail("b.dng was not written")
    } catch {}
    XCTAssertEqual(vm.failed.map(\.asset.displayName), ["b.dng"])

    // The alert clears its error as it closes, before the retry runs.
    vm.clearApplyError()
    await library.setOffline([])
    try await vm.retryFailed()
    XCTAssertTrue(vm.failed.isEmpty)
    let writes = await library.writes
    XCTAssertEqual(writes, [["a.dng", "b.dng", "c.dng"], ["b.dng"]])
    let saved = await library.sidecars
    XCTAssertEqual(saved.count, 3)
  }

  func testOpenPhotoSavesItsUnsavedEditsFirstAndShowsTheNewRating() async throws {
    var model = AdjustmentModel.default
    model.exposure = 0.5
    let store = SessionStore(model, CullingState(stars: 1, flag: .pick))
    let asset = photo("open.dng")
    let session = EditSession(asset: asset, remoteSidecarStore: store)
    await session.loadSidecar()
    session.model.exposure = 1.25
    session.culling.stars = 2

    let library = Library(["open.dng": sidecar(city: "Oslo", stars: 1)])
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(library))
    await vm.loadExistingMetadata()
    XCTAssertEqual(vm.commonStars, 2, "The rating not saved yet is shown")
    vm.touchedMetadata.stars = 4
    try await vm.apply()

    let (savedModel, _) = await store.saved
    XCTAssertEqual(savedModel.exposure, 1.25)
    XCTAssertEqual(session.model.exposure, 1.25)
    XCTAssertEqual(session.culling.stars, 4)
    XCTAssertEqual(session.culling.flag, .pick, "Untouched fields stay")
    let writes = await library.writes
    XCTAssertEqual(writes, [["open.dng"]])
  }

  func testOpenPhotoWithNothingToSaveDoesNotWriteItsOldRatingBack() async throws {
    let store = SessionStore(.default, CullingState(stars: 1))
    let asset = photo("open.dng")
    let session = EditSession(asset: asset, remoteSidecarStore: store)
    await session.loadSidecar()

    // Rated 5 on the web since this photo was opened.
    let library = Library(["open.dng": sidecar(city: "Oslo", stars: 5)])
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(library))
    await vm.loadExistingMetadata()
    XCTAssertEqual(vm.commonStars, 5)
    vm.touchedMetadata.flag = .pick
    try await vm.apply()
    try await session.flushPendingSidecarWriteConfirmed()
    let saves = await store.saves
    XCTAssertEqual(saves, 0)
    XCTAssertEqual(session.culling.flag, .pick)
  }

  func testOpenPhotoWhoseEditsCannotBeSavedIsReportedAndNotWritten() async {
    let store = SessionStore(.default, CullingState(), saveFails: true)
    let open = photo("open.dng")
    let session = EditSession(asset: open, remoteSidecarStore: store)
    await session.loadSidecar()
    session.culling.stars = 2
    let library = Library([:])
    let vm = BatchMetadataViewModel(
      assets: [open, photo("a.dng")], sessions: [open.id: session], host: host(library))
    vm.touchedMetadata.stars = 4
    try? await vm.apply()
    XCTAssertEqual(vm.failed.map(\.asset.displayName), ["open.dng"])
    XCTAssertEqual(session.culling.stars, 2)
    let writes = await library.writes
    XCTAssertEqual(writes, [["a.dng"]])
  }

  func testOpenPhotoTheHostCouldNotWriteKeepsShowingItsOldRating() async {
    let asset = photo("open.dng")
    let session = EditSession(
      asset: asset, remoteSidecarStore: SessionStore(.default, CullingState(stars: 1)))
    await session.loadSidecar()
    let library = Library([:])
    await library.setOffline(["open.dng"])
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(library))
    vm.touchedMetadata.stars = 4
    try? await vm.apply()
    XCTAssertEqual(session.culling.stars, 1)
  }

  func testGridPhotoWithOnlyItsRatingReadKeepsTheNewRatingWhenOpened() async throws {
    let asset = photo("grid.dng")
    let session = EditSession(
      asset: asset,
      remoteSidecarStore: SessionStore(.default, CullingState(stars: 1, flag: .pick)))
    await session.loadCullingForBrowse()
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(Library([:])))
    vm.touchedMetadata.stars = 4
    try await vm.apply()
    XCTAssertEqual(session.culling.stars, 4)

    await session.loadSidecar()
    XCTAssertEqual(session.culling.stars, 4)
    XCTAssertEqual(session.culling.flag, .pick)
  }

  func testPhotoTheHostDoesNotHandleIsStillReported() async {
    let elsewhere = AssetRef(
      displayName: "other.dng", hintExtension: "dng", stableID: "elsewhere",
      bytesProvider: { throw Offline() })
    let vm = BatchMetadataViewModel(
      assets: [elsewhere], sessions: [:], host: host(Library([:])))
    vm.touchedMetadata.title = "Harbor"
    try? await vm.apply()
    XCTAssertTrue(vm.failed.first?.error is BatchMetadataViewModel.UnsupportedSourceError)
  }

  func testLocalVideoWithMetadataOnlySidecarReads() async throws {
    let url = FileManager.default.temporaryDirectory
      .appendingPathComponent(UUID().uuidString).appendingPathExtension("mov")
    try Data().write(to: url)
    var metadata = XmpMetadata()
    metadata.city = "Oslo"
    try await XMPSidecarStore(rawURL: url).writeMetadataOnly(metadata)
    let vm = BatchMetadataViewModel(assets: [AssetRef(url: url)], sessions: [:])
    await vm.loadExistingMetadata()
    XCTAssertTrue(vm.unread.isEmpty)
    XCTAssertEqual(vm.commonMetadata.city, "Oslo")
  }
}
