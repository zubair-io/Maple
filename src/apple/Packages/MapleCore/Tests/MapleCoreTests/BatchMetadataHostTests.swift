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

  private var folder: URL!

  override func setUp() async throws {
    try await super.setUp()
    folder = FileManager.default.temporaryDirectory
      .appendingPathComponent(UUID().uuidString, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  }

  override func tearDown() async throws {
    try? FileManager.default.setAttributes(
      [.posixPermissions: 0o755], ofItemAtPath: folder.path)
    try? FileManager.default.removeItem(at: folder)
    try await super.tearDown()
  }

  /// The host's photo folder: real sidecars, read and written the way Maple
  /// saves a local photo's metadata. Only the connection to it is pretended.
  private actor Library {
    let folder: URL
    var offline: Set<String> = []
    private(set) var writes: [[String]] = []

    init(_ folder: URL) { self.folder = folder }

    func setOffline(_ names: Set<String>) { offline = names }

    func read(_ name: String) throws -> String? {
      if offline.contains(name) { throw Offline() }
      let sidecar = SidecarPath.sidecarURL(for: folder.appendingPathComponent(name))
      guard FileManager.default.fileExists(atPath: sidecar.path) else { return nil }
      return try String(contentsOf: sidecar, encoding: .utf8)
    }

    func write(_ photos: [AssetRef], _ touched: TouchedMetadata) async
      -> [AssetRef.ID: any Error]
    {
      writes.append(photos.map(\.displayName))
      var failures: [AssetRef.ID: any Error] = [:]
      for photo in photos {
        do {
          if offline.contains(photo.displayName) { throw Offline() }
          try await Self.save(touched, to: folder.appendingPathComponent(photo.displayName))
        } catch { failures[photo.id] = error }
      }
      return failures
    }

    @MainActor private static func save(_ touched: TouchedMetadata, to photo: URL) async throws {
      let writer = BatchMetadataViewModel(assets: [AssetRef(url: photo)], sessions: [:])
      writer.touchedMetadata = touched
      try await writer.apply()
    }
  }

  private func url(_ name: String) -> URL { folder.appendingPathComponent(name) }

  private func photo(_ name: String) throws -> AssetRef {
    try Data().write(to: url(name))
    return AssetRef(
      displayName: name, hintExtension: "dng", stableID: "host:\(name)",
      bytesProvider: { throw Offline() })
  }

  private func host(_ library: Library) -> BatchMetadataHost {
    BatchMetadataHost(
      handles: { $0.stableID?.hasPrefix("host:") == true },
      readSidecar: { try await library.read($0.displayName) },
      write: { await library.write($0, $1) })
  }

  /// A session on the host's photo, saving to the same sidecar file.
  private func session(_ asset: AssetRef) -> EditSession {
    EditSession(
      asset: asset, remoteSidecarStore: XMPSidecarStore(rawURL: url(asset.displayName)))
  }

  /// Another client's save, through a store of its own.
  private func saveElsewhere(
    _ name: String, model: AdjustmentModel = .default, _ culling: CullingState,
    city: String? = nil
  ) async throws {
    let store = XMPSidecarStore(rawURL: url(name))
    _ = try await store.loadIfPresent()
    if let city {
      var metadata = XmpMetadata()
      metadata.city = city
      await store.update(model: model, culling: culling, metadata: metadata)
    }
    try await store.writeConfirmed(model: model, culling: culling)
  }

  private func sidecar(_ name: String) throws -> String {
    try String(contentsOf: SidecarPath.sidecarURL(for: url(name)), encoding: .utf8)
  }

  private func saved(_ name: String) throws -> (AdjustmentModel, CullingState) {
    try XMPParser.parse(try sidecar(name))
  }

  func testReadsHostPhotosAndShowsWhatDiffersAsMixed() async throws {
    try await saveElsewhere("a.dng", CullingState(stars: 3), city: "Oslo")
    try await saveElsewhere("b.dng", CullingState(stars: 3), city: "Bergen")
    let vm = BatchMetadataViewModel(
      assets: [try photo("a.dng"), try photo("b.dng")], sessions: [:],
      host: host(Library(folder)))
    await vm.loadExistingMetadata()

    XCTAssertTrue(vm.unread.isEmpty)
    XCTAssertTrue(vm.mixedFields.contains(.city))
    XCTAssertFalse(vm.mixedFields.contains(.rating))
    XCTAssertEqual(vm.commonStars, 3)
  }

  func testPhotoWithoutSidecarReadsAsEmptyNotAsFailed() async throws {
    let vm = BatchMetadataViewModel(
      assets: [try photo("new.dng")], sessions: [:], host: host(Library(folder)))
    await vm.loadExistingMetadata()
    XCTAssertTrue(vm.unread.isEmpty)
    XCTAssertTrue(vm.mixedFields.isEmpty)
  }

  func testUnreadPhotoIsNamedAndCanBeReadAgain() async throws {
    try await saveElsewhere("a.dng", CullingState(stars: 1), city: "Oslo")
    try await saveElsewhere("b.dng", CullingState(stars: 2), city: "Bergen")
    let library = Library(folder)
    await library.setOffline(["b.dng"])
    let vm = BatchMetadataViewModel(
      assets: [try photo("a.dng"), try photo("b.dng")], sessions: [:], host: host(library))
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
    let library = Library(folder)
    await library.setOffline(["b.dng"])
    let vm = BatchMetadataViewModel(
      assets: [try photo("a.dng"), try photo("b.dng")], sessions: [:], host: host(library))
    await vm.loadExistingMetadata()
    vm.leaveOutUnread()
    vm.touchedMetadata.title = "Harbor"
    try await vm.apply()
    let writes = await library.writes
    XCTAssertEqual(writes, [["a.dng"]])
    XCTAssertEqual(XMPParser.parseMetadata(try sidecar("a.dng")).title, "Harbor")
    XCTAssertThrowsError(try sidecar("b.dng"))
  }

  func testFailedPhotoIsNamedAndRetriedAlone() async throws {
    let library = Library(folder)
    let vm = BatchMetadataViewModel(
      assets: [try photo("a.dng"), try photo("b.dng"), try photo("c.dng")], sessions: [:],
      host: host(library))
    await vm.loadExistingMetadata()
    vm.touchedMetadata.title = "Harbor"
    await library.setOffline(["b.dng"])
    do {
      try await vm.apply()
      XCTFail("b.dng was not written")
    } catch {}
    XCTAssertEqual(vm.failed.map(\.asset.displayName), ["b.dng"])
    XCTAssertThrowsError(try sidecar("b.dng"))

    // The alert clears its error as it closes, before the retry runs.
    vm.clearApplyError()
    await library.setOffline([])
    try await vm.retryFailed()
    XCTAssertTrue(vm.failed.isEmpty)
    let writes = await library.writes
    XCTAssertEqual(writes, [["a.dng", "b.dng", "c.dng"], ["b.dng"]])
    for name in ["a.dng", "b.dng", "c.dng"] {
      XCTAssertEqual(XMPParser.parseMetadata(try sidecar(name)).title, "Harbor", name)
    }
  }

  func testOpenPhotoSavesItsUnsavedEditsFirstAndShowsTheNewRating() async throws {
    var model = AdjustmentModel.default
    model.exposure = 0.5
    try await saveElsewhere(
      "open.dng", model: model, CullingState(stars: 1, flag: .pick), city: "Oslo")
    let asset = try photo("open.dng")
    let session = session(asset)
    await session.loadSidecar()
    session.model.exposure = 1.25
    session.culling.stars = 2

    let library = Library(folder)
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(library))
    await vm.loadExistingMetadata()
    XCTAssertEqual(vm.commonStars, 2, "The rating not saved yet is shown")
    vm.touchedMetadata.stars = 4
    try await vm.apply()

    let (savedModel, savedCulling) = try saved("open.dng")
    XCTAssertEqual(savedModel.exposure, 1.25)
    XCTAssertEqual(savedCulling, CullingState(stars: 4, flag: .pick), "Untouched fields stay")
    XCTAssertEqual(session.model.exposure, 1.25)
    XCTAssertEqual(session.culling, savedCulling)
    XCTAssertEqual(XMPParser.parseMetadata(try sidecar("open.dng")).city, "Oslo")
    let writes = await library.writes
    XCTAssertEqual(writes, [["open.dng"]])
  }

  func testOpenPhotoSavedLaterKeepsWhatTheHostWroteAndUnknownFields() async throws {
    try Data(XMPPassthroughTests.lightroomSidecar.utf8)
      .write(to: SidecarPath.sidecarURL(for: url("open.dng")))
    let unknown = XMPParser.parsePassthrough(XMPPassthroughTests.lightroomSidecar)
    XCTAssertFalse(unknown.unknownAttributes.isEmpty)
    let asset = try photo("open.dng")
    let session = session(asset)
    await session.loadSidecar()
    XCTAssertTrue(session.hasLoadedSidecar)
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(Library(folder)))
    vm.touchedMetadata.title = "Harbor"
    vm.touchedMetadata.stars = 4
    try await vm.apply()

    session.model.exposure = 1.25
    try await session.flushPendingSidecarWriteConfirmed()

    let reread = try await XMPSidecarStore(rawURL: url("open.dng")).load()
    XCTAssertEqual(reread.0.exposure, 1.25)
    XCTAssertEqual(reread.1.stars, 4)
    let xml = try sidecar("open.dng")
    XCTAssertEqual(XMPParser.parseMetadata(xml).title, "Harbor")
    XCTAssertEqual(
      XMPParser.parsePassthrough(xml).unknownAttributes, unknown.unknownAttributes)
  }

  func testOpenPhotoWithNothingToSaveDoesNotWriteItsOldRatingBack() async throws {
    try await saveElsewhere("open.dng", CullingState(stars: 1), city: "Oslo")
    let asset = try photo("open.dng")
    let session = session(asset)
    await session.loadSidecar()
    // Rated 5 on the web since this photo was opened.
    try await saveElsewhere("open.dng", CullingState(stars: 5))

    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(Library(folder)))
    await vm.loadExistingMetadata()
    XCTAssertEqual(vm.commonStars, 5)
    vm.touchedMetadata.flag = .pick
    try await vm.apply()
    let written = try sidecar("open.dng")
    try await session.flushPendingSidecarWriteConfirmed()
    XCTAssertEqual(try sidecar("open.dng"), written, "Nothing is saved again")
    XCTAssertEqual(try saved("open.dng").1, CullingState(stars: 5, flag: .pick))
    XCTAssertEqual(session.culling.flag, .pick)
  }

  /// An open photo rated 1, after batch metadata rated it 4.
  private func openPhotoRatedFourByTheHost() async throws -> EditSession {
    try await saveElsewhere("open.dng", CullingState(stars: 1), city: "Oslo")
    let asset = try photo("open.dng")
    let session = session(asset)
    await session.loadSidecar()
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(Library(folder)))
    vm.touchedMetadata.stars = 4
    try await vm.apply()
    XCTAssertEqual(session.culling.stars, 4)
    return session
  }

  func testOpenPhotoRatedBackToItsOldRatingAfterTheHostSavedKeepsThatEdit() async throws {
    let session = try await openPhotoRatedFourByTheHost()
    session.culling.stars = 1
    try await session.flushPendingSidecarWriteConfirmed()
    XCTAssertEqual(try saved("open.dng").1.stars, 1)
  }

  func testOpenPhotoRatedElsewhereAfterTheHostSavedKeepsThatRatingThroughAnotherEdit()
    async throws
  {
    let session = try await openPhotoRatedFourByTheHost()
    try await saveElsewhere("open.dng", CullingState(stars: 5))
    session.model.exposure = 0.75
    try await session.flushPendingSidecarWriteConfirmed()
    let (model, culling) = try saved("open.dng")
    XCTAssertEqual(culling.stars, 5)
    XCTAssertEqual(model.exposure, 0.75)
  }

  func testOpenPhotoWhoseNewSidecarCannotBeReadMergesItsNextSave() async throws {
    try await saveElsewhere("open.dng", CullingState(stars: 1), city: "Oslo")
    let asset = try photo("open.dng")
    let session = session(asset)
    await session.loadSidecar()
    let sidecarURL = SidecarPath.sidecarURL(for: url("open.dng"))
    let library = Library(folder)
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session],
      host: BatchMetadataHost(
        handles: { _ in true }, readSidecar: { try await library.read($0.displayName) },
        write: { photos, touched in
          let failures = await library.write(photos, touched)
          try? FileManager.default.setAttributes(
            [.posixPermissions: 0], ofItemAtPath: sidecarURL.path)
          return failures
        }))
    vm.touchedMetadata.stars = 4
    try await vm.apply()
    XCTAssertEqual(session.culling.stars, 1, "It shows what its next save is based on")

    try FileManager.default.setAttributes(
      [.posixPermissions: 0o644], ofItemAtPath: sidecarURL.path)
    session.model.exposure = 0.75
    try await session.flushPendingSidecarWriteConfirmed()
    let (model, culling) = try saved("open.dng")
    XCTAssertEqual(culling.stars, 4)
    XCTAssertEqual(model.exposure, 0.75)
  }

  func testOpenPhotoEditedWhileTheHostSavesKeepsBothAndSavesTheEdit() async throws {
    try await saveElsewhere("open.dng", CullingState(stars: 1), city: "Oslo")
    let asset = try photo("open.dng")
    let session = session(asset)
    await session.loadSidecar()
    let library = Library(folder)
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session],
      host: BatchMetadataHost(
        handles: { _ in true }, readSidecar: { try await library.read($0.displayName) },
        write: { photos, touched in
          let failures = await library.write(photos, touched)
          await MainActor.run { session.model.exposure = 0.75 }
          return failures
        }))
    vm.touchedMetadata.stars = 4
    try await vm.apply()
    try await session.flushPendingSidecarWriteConfirmed()
    let (model, culling) = try saved("open.dng")
    XCTAssertEqual(culling.stars, 4)
    XCTAssertEqual(model.exposure, 0.75)
    XCTAssertEqual(session.culling.stars, 4)
    XCTAssertEqual(session.model.exposure, 0.75)
  }

  func testOpenPhotoWhoseEditsCannotBeSavedIsReportedAndNotWritten() async throws {
    let open = try photo("open.dng")
    let session = session(open)
    await session.loadSidecar()
    session.culling.stars = 2
    // The session's own save is refused; the host is not asked for the photo.
    try FileManager.default.setAttributes(
      [.posixPermissions: 0o555], ofItemAtPath: folder.path)
    let library = Library(folder)
    let vm = BatchMetadataViewModel(
      assets: [open], sessions: [open.id: session], host: host(library))
    vm.touchedMetadata.stars = 4
    try? await vm.apply()
    XCTAssertEqual(vm.failed.map(\.asset.displayName), ["open.dng"])
    XCTAssertEqual(session.culling.stars, 2)
    let refused = await library.writes
    XCTAssertTrue(refused.isEmpty)

    try FileManager.default.setAttributes(
      [.posixPermissions: 0o755], ofItemAtPath: folder.path)
    try await vm.retryFailed()
    XCTAssertEqual(try saved("open.dng").1.stars, 4)
  }

  func testOpenPhotoTheHostCouldNotWriteKeepsShowingItsOldRating() async throws {
    try await saveElsewhere("open.dng", CullingState(stars: 1))
    let asset = try photo("open.dng")
    let session = session(asset)
    await session.loadSidecar()
    let library = Library(folder)
    await library.setOffline(["open.dng"])
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(library))
    vm.touchedMetadata.stars = 4
    try? await vm.apply()
    XCTAssertEqual(session.culling.stars, 1)
    XCTAssertEqual(try saved("open.dng").1.stars, 1)
  }

  func testGridPhotoWithOnlyItsRatingReadKeepsTheNewRatingWhenOpened() async throws {
    try await saveElsewhere("grid.dng", CullingState(stars: 1, flag: .pick))
    let asset = try photo("grid.dng")
    let session = session(asset)
    await session.loadCullingForBrowse()
    XCTAssertEqual(session.culling.stars, 1)
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(Library(folder)))
    vm.touchedMetadata.stars = 4
    try await vm.apply()
    XCTAssertEqual(session.culling.stars, 4)

    await session.loadSidecar()
    XCTAssertEqual(session.culling, CullingState(stars: 4, flag: .pick))
  }

  func testGridPhotoRatedElsewhereAfterTheHostSavedShowsThatRatingAndWritesNothing()
    async throws
  {
    try await saveElsewhere("grid.dng", CullingState(stars: 1))
    let asset = try photo("grid.dng")
    let session = session(asset)
    await session.loadCullingForBrowse()
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(Library(folder)))
    vm.touchedMetadata.stars = 4
    try await vm.apply()
    XCTAssertEqual(session.culling.stars, 4)

    try await saveElsewhere("grid.dng", CullingState(stars: 5))
    let written = try sidecar("grid.dng")
    await session.loadSidecar()
    try await session.flushPendingSidecarWriteConfirmed()
    XCTAssertEqual(session.culling.stars, 5)
    XCTAssertEqual(try sidecar("grid.dng"), written)
  }

  func testGridPhotoRatedByTheUserAfterTheHostSavedKeepsThatRating() async throws {
    try await saveElsewhere("grid.dng", CullingState(stars: 1))
    let asset = try photo("grid.dng")
    let session = session(asset)
    await session.loadCullingForBrowse()
    let vm = BatchMetadataViewModel(
      assets: [asset], sessions: [asset.id: session], host: host(Library(folder)))
    vm.touchedMetadata.flag = .pick
    try await vm.apply()
    session.culling.stars = 3
    try await session.flushPendingSidecarWriteConfirmed()
    XCTAssertEqual(try saved("grid.dng").1, CullingState(stars: 3, flag: .pick))
  }

  func testPhotoTheHostDoesNotHandleIsStillReported() async {
    let elsewhere = AssetRef(
      displayName: "other.dng", hintExtension: "dng", stableID: "elsewhere",
      bytesProvider: { throw Offline() })
    let vm = BatchMetadataViewModel(
      assets: [elsewhere], sessions: [:], host: host(Library(folder)))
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
