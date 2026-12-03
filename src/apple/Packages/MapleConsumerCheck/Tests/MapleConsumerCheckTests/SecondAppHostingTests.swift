// Hosts each second-app screen once, headless: enough to prove the views can
// be built and laid out from public API. No RAW is opened; the editor points
// at a file that does not exist and shows its empty canvas.

import CoreImage
import MapleConsumerCheck
import MapleLibrary
import MapleLibraryUI
import MapleRender
import SwiftUI
import XCTest

#if canImport(AppKit)
  import AppKit
#elseif canImport(UIKit)
  import UIKit
#endif

@MainActor
final class SecondAppHostingTests: XCTestCase {
  private let size = CGSize(width: 1200, height: 800)

  func testAnotherAppCanHostTheFullEditor() {
    let missing = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString).dng")
    host(SecondAppEditor(fileURL: missing, onClose: {}) { _ in Text("Export") })
  }

  func testAnotherAppCanHostTheEditorViewWithItsOwnState() {
    let missing = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString).dng")
    host(SecondAppEditorScreen(session: EditSession(asset: AssetRef(url: missing)), onClose: {}))
  }

  func testAnotherAppCanHostTheLibrary() {
    host(SecondAppLibrary(onEdit: { _ in }))
  }

  func testAnotherAppCanFollowTheLocalFolderOnScreen() async throws {
    let folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let browse = BrowseViewModel()
    XCTAssertNil(browse.currentFolderURL)

    await browse.loadFolder(url: folder)
    XCTAssertEqual(browse.currentFolderURL, folder)

    browse.beginLoadingPhotosFilter()
    XCTAssertNil(browse.currentFolderURL)

    await browse.loadFolder(url: folder)
    browse.clear()
    XCTAssertNil(browse.currentFolderURL)
  }

  func testAFolderThatFailsToLoadIsNotTheFolderOnScreen() async {
    let missing = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString)", isDirectory: true)
    let browse = BrowseViewModel()

    await browse.loadFolder(url: missing)

    XCTAssertNotNil(browse.loadError)
    XCTAssertNil(browse.currentFolderURL)
  }

  func testAnotherAppsRemoteSourceListsAssetsThatCarryItsOwnReference() async throws {
    let source = SecondAppRemoteSource(account: "second.test/ada", photos: ["41": Data([1])])
    let browse = BrowseViewModel()
    await browse.loadSource(source)
    XCTAssertNil(browse.loadError)
    let asset = try XCTUnwrap(browse.assets.first)
    let reference = SecondAppAssetReference(account: "second.test/ada", serverID: 41)
    XCTAssertEqual(asset.hostReference as? SecondAppAssetReference, reference)
    XCTAssertEqual(asset.thumbnailProvenance, .remote(origin: "second.test/ada"))

    let renamed = try asset.renamedSMB(to: "renamed.dng", at: "/renamed.dng", source: SMBSource())
    XCTAssertEqual(renamed.hostReference as? SecondAppAssetReference, reference)

    let item = PhotoGridItem(local: asset, source: source, overlays: GridCellOverlays())
    XCTAssertEqual(item.id, "41")
    XCTAssertEqual(asset.sourcelessThumbnailKey, "41")
  }

  func testAStackedPairOnTheAppsServerNamesItsJpegByTheAppsOwnReference() {
    let source = SecondAppRemoteSource(account: "second.test/ada", photos: ["41": Data([1])])
    let raw = SecondAppAssetReference(account: "second.test/ada", serverID: 41)
    let jpeg = SecondAppAssetReference(account: "second.test/ada", serverID: 42)

    let pair = source.stackedPair(raw: raw, jpeg: jpeg, stem: "IMG_1")

    XCTAssertEqual(pair.stack?.hostCompanion as? SecondAppAssetReference, jpeg)
    XCTAssertNil(pair.stack?.localCompanionURL)
    XCTAssertNil(pair.stack?.smbCompanionRef)
    XCTAssertEqual(pair.stack?.companionFilename(forPrimaryFilename: "Trip.dng"), "Trip.jpg")
  }

  func testAFolderLevelTheAppListsItselfIsPutOnTheGridAndTheNewestLoadWins() async {
    let source = SecondAppRemoteSource(account: "second.test/ada", photos: ["41": Data([1])])
    let raw = SecondAppAssetReference(account: "second.test/ada", serverID: 41)
    let jpeg = SecondAppAssetReference(account: "second.test/ada", serverID: 42)
    let browse = BrowseViewModel()
    let (slowMayFinish, release) = AsyncStream<Void>.makeStream()
    let (slowStarted, started) = AsyncStream<Void>.makeStream()

    let slow = Task {
      await browse.loadHostListing(from: source) {
        started.finish()
        for await _ in slowMayFinish {}
        return .init(assets: [])
      }
    }
    for await _ in slowStarted {}
    await browse.loadHostListing(from: source) {
      .init(
        assets: [source.stackedPair(raw: raw, jpeg: jpeg, stem: "IMG_1")],
        subfolders: [URL(fileURLWithPath: "/ada/2026")])
    }
    release.finish()
    await slow.value

    XCTAssertEqual(browse.assets.map(\.displayName), ["IMG_1.dng"])
    XCTAssertEqual(browse.subfolders.map(\.path), ["/ada/2026"])
    XCTAssertNotNil(browse.currentSource as? SecondAppRemoteSource)
    XCTAssertNil(browse.loadError)
    XCTAssertFalse(browse.isLoading)
  }

  func testAThumbnailTheServerRendersAgainIsFetchedOnceMore() async throws {
    let id = String(Int.random(in: 1_000_000...9_999_999))
    let source = SecondAppRemoteSource(account: "second.test/ada", photos: [id: Data([1])])
    source.serverRenderedThumbnail(of: id, stamp: "first")
    let browse = BrowseViewModel()
    await browse.loadSource(source)
    let asset = try XCTUnwrap(browse.assets.first)
    defer { Task { await ThumbnailDiskCache.shared.removeThumbnail(forKey: id) } }

    let first = await ThumbnailLoader.shared.load(for: asset, from: source)
    let cached = await ThumbnailLoader.shared.load(for: asset, from: source)
    XCTAssertEqual(first, cached)
    var requests = await source.thumbnailRequests
    XCTAssertEqual(requests, 1)

    source.serverRenderedThumbnail(of: id, stamp: "second")
    let replaced = await ThumbnailLoader.shared.load(for: asset, from: source)
    _ = await ThumbnailLoader.shared.load(for: asset, from: source)
    requests = await source.thumbnailRequests
    XCTAssertEqual(requests, 2)
    XCTAssertNotEqual(replaced, first)
    XCTAssertEqual(
      Array(ThumbnailRetry.schedule(for: asset, from: source).prefix(4)),
      [.seconds(2), .seconds(6), .seconds(15), .seconds(30)])
  }

  func testASavedSelectionOfTheAppsOwnSourceIsHandedBackOnRestore() async throws {
    let suite = "maple-consumer-check-\(UUID().uuidString)"
    let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
    defer { defaults.removePersistentDomain(forName: suite) }
    let payload = Data(#"{"account":"second.test/ada","folder":41}"#.utf8)
    SourceSelectionStore.save(.host(kind: "second-app", payload: payload), to: defaults)

    var opened: [Data] = []
    var fallbacks = 0
    let actions = SourceRestoreActions(
      openFolder: { _, _ in },
      connectSMB: { _ in nil },
      openHostSource: { kind, saved in
        guard kind == "second-app" else { return .unavailable }
        opened.append(saved)
        return .opening(nil)
      },
      autoPickInitialSource: { fallbacks += 1 })
    await SourceRestore.run(actions, handle: SourceRestoreHandle(), defaults: defaults)

    XCTAssertEqual(opened, [payload])
    XCTAssertEqual(fallbacks, 0)
    XCTAssertEqual(
      SourceSelectionStore.load(from: defaults), .host(kind: "second-app", payload: payload))
  }

  func testARowOfTheAppsOwnSectionIsTheSelectedOneWhileTheSelectionHoldsIt() {
    let first = SecondAppServerSection.rows[0]
    let second = SecondAppServerSection.rows[1]
    var selection = LibrarySelection.folder(path: "/photos")
    let binding = Binding(get: { selection }, set: { selection = $0 })
    host(SecondAppServerSection(selection: binding))

    binding.wrappedValue = .host(first)
    XCTAssertEqual(selection, .host(first))
    XCTAssertNotEqual(selection, .host(second))
    XCTAssertNotEqual(selection, .folder(path: "/photos"), "no row of Maple's is selected with it")
  }

  func testAnotherAppCanHostAGridOfItsOwnBadgedTiles() async {
    let source = SecondAppRemoteSource(account: "second.test/ada", photos: ["51": Data([1])])
    let browse = BrowseViewModel()
    await browse.loadSource(source)
    let items = SecondAppBadgedGrid.items(source: source, assets: browse.assets)
    XCTAssertEqual(items.map(\.id), ["51"])
    XCTAssertEqual(
      items.first?.overlays.badge,
      GridCellBadge(icon: "cloud", accessibilityLabel: "Kept on the server only"))
    XCTAssertNotEqual(
      items.first, PhotoGridItem(local: browse.assets[0], source: source, overlays: GridCellOverlays()),
      "a badge is part of what makes a tile redraw")
    XCTAssertEqual(
      items.first?.accessibilityLabel(multiSelectChecked: nil), "51.dng, Kept on the server only",
      "the badge is heard, not only seen")
    host(SecondAppBadgedGrid(source: source, assets: browse.assets))
  }

  func testTheInfoPaneAsksTheAppForItsOwnPartAboutThePhotoItShows() {
    let reference = SecondAppAssetReference(account: "second.test/ada", serverID: 61)
    let asset = AssetRef(
      displayName: "61.dng", hintExtension: "dng", stableID: "61",
      thumbnailProvenance: .remote(origin: "second.test/ada"), hostReference: reference,
      bytesProvider: { throw CancellationError() })
    var asked: [SecondAppAssetReference] = []

    host(
      SecondAppInfoPane(session: EditSession(asset: asset)) { reference in
        asked.append(reference)
        return "Seen by 3 people"
      })

    XCTAssertFalse(asked.isEmpty, "the pane drew the app's part")
    XCTAssertEqual(Set(asked), [reference], "and asked about the photo it shows")
  }

  func testTheHistogramAsksTheAppForOneItAlreadyHasBeforeTheFirstFrame() async {
    final class Asked: @unchecked Sendable {
      private let lock = NSLock()
      private var references: [SecondAppAssetReference] = []
      func record(_ reference: SecondAppAssetReference) { lock.withLock { references.append(reference) } }
      var all: [SecondAppAssetReference] { lock.withLock { references } }
    }
    let reference = SecondAppAssetReference(account: "second.test/ada", serverID: 61)
    let asset = AssetRef(
      displayName: "61.dng", hintExtension: "dng", stableID: "61",
      thumbnailProvenance: .remote(origin: "second.test/ada"), hostReference: reference,
      bytesProvider: { throw CancellationError() })
    let asked = Asked()

    let onScreen = keepOnScreen(
      SecondAppHistogram(session: EditSession(asset: asset)) { reference in
        asked.record(reference)
        return RGBHistogram(r: [0, 4, 1], g: [1, 3, 2], b: [2, 2, 3])
      })
    defer { onScreen() }
    let deadline = ContinuousClock.now + .seconds(5)
    while asked.all.isEmpty, ContinuousClock.now < deadline {
      try? await Task.sleep(for: .milliseconds(20))
    }

    XCTAssertEqual(asked.all.first, reference, "no frame has been presented, so the app is asked")
  }

  func testTheAppIsAskedForItsHistogramWhileThePhotosBytesAreStillArriving() async {
    final class Download: @unchecked Sendable {
      private let lock = NSLock()
      private var started = false
      private var waiting: [CheckedContinuation<Void, Never>] = []
      private var finished = false
      private var askedWhileWaiting = false
      var hasStarted: Bool { lock.withLock { started } }
      var wasAskedWhileWaiting: Bool { lock.withLock { askedWhileWaiting } }
      func recordAsk() { lock.withLock { if started && !finished { askedWhileWaiting = true } } }
      func bytes() async throws -> Data {
        await withCheckedContinuation { continuation in
          let resumeNow = lock.withLock {
            started = true
            if finished { return true }
            waiting.append(continuation)
            return false
          }
          if resumeNow { continuation.resume() }
        }
        throw CancellationError()
      }
      func finish() {
        let resumed = lock.withLock {
          finished = true
          defer { waiting = [] }
          return waiting
        }
        resumed.forEach { $0.resume() }
      }
    }
    let download = Download()
    let asset = AssetRef(
      displayName: "62.dng", hintExtension: "dng", stableID: "62",
      thumbnailProvenance: .remote(origin: "second.test/ada"),
      hostReference: SecondAppAssetReference(account: "second.test/ada", serverID: 62),
      bytesProvider: { try await download.bytes() })
    let session = EditSession(asset: asset)
    session.previewSize = CGSize(width: 800, height: 600)
    let renderDeadline = ContinuousClock.now + .seconds(5)
    while !download.hasStarted, ContinuousClock.now < renderDeadline {
      try? await Task.sleep(for: .milliseconds(20))
    }
    XCTAssertTrue(download.hasStarted, "the first render is waiting for the photo's bytes")

    let onScreen = keepOnScreen(
      SecondAppHistogram(session: session) { _ in
        download.recordAsk()
        return RGBHistogram(r: [0, 4, 1], g: [1, 3, 2], b: [2, 2, 3])
      })
    let deadline = ContinuousClock.now + .seconds(3)
    while !download.wasAskedWhileWaiting, ContinuousClock.now < deadline {
      try? await Task.sleep(for: .milliseconds(20))
    }
    let askedInTime = download.wasAskedWhileWaiting
    download.finish()
    onScreen()

    XCTAssertTrue(askedInTime, "the app is asked without waiting for the render to end")
  }

  func testAnotherAppsSinkReceivesTheDevelopedPreviewOfItsOwnAsset() async throws {
    actor ServerPreviews: DisplayPreviewSink {
      private(set) var uploads: [Data] = []
      func write(_ bytes: Data) async { uploads.append(bytes) }
    }
    let previews = ServerPreviews()
    let asset = AssetRef(
      displayName: "61.dng", hintExtension: "dng", stableID: "61",
      thumbnailProvenance: .remote(origin: "second.test/ada"),
      hostReference: SecondAppAssetReference(account: "second.test/ada", serverID: 61),
      bytesProvider: { throw CancellationError() })
    let session = EditSession(asset: asset, previewSink: previews)

    let frame = CIImage(color: CIColor(red: 0.4, green: 0.6, blue: 0.2))
      .cropped(to: CGRect(x: 0, y: 0, width: 1_600, height: 1_200))
    session.scheduleDisplayPreviewPersist(frame)
    await session.persistDisplayPreviewOnExit()

    let uploads = await previews.uploads
    XCTAssertEqual(uploads.count, 1)
    XCTAssertEqual(uploads.first?[4..<8], Data("ftyp".utf8), "what it is handed is an encoded AVIF")
  }

  func testAnotherAppsStitcherRunsElsewhereAndHandsBackItsOwnResult() async throws {
    let stitcher = SecondAppPanoStitcher()
    let session = PanoMergeSession(stitcher: stitcher, availableMemory: { 1 })
    XCTAssertTrue(session.stitcher === stitcher)
    XCTAssertFalse(session.stitcher.runsInDeviceMemory)
    XCTAssertFalse(session.stitcher.supportsEdges)
    XCTAssertFalse(session.stitcher.supportsSeamEditing)
    session.setSeamConstraints(SeamConstraintsRequest(canvas: .init(width: 8, height: 4), regions: []))
    XCTAssertNil(session.options.seamConstraints, "a stitcher that takes no seam regions is given none")
    XCTAssertNotNil(session.seamAuthoringDisabledReason)
    XCTAssertFalse(session.stitchBlockedByMemory, "one byte of memory does not refuse a server stitch")

    let frames = (0..<3).map { AssetRef.preview(displayName: "IMG_\($0).dng") }
    let result = try await stitcher.stitch(
      assets: frames, options: .default, alignment: nil, maxCanvasPixels: nil, progress: { _, _ in })
    XCTAssertEqual(
      result.hostResult as? SecondAppPanoStitcher.Stored, SecondAppPanoStitcher.Stored(serverID: 71))

    let fallback = PanoMatcherOutcome.classicalFallback(reason: "not installed on the server")
    XCTAssertEqual(
      fallback.note(onThisDevice: session.stitcher.runsInDeviceMemory)?.contains("this device"),
      false, "a fallback on the app's server is not blamed on this device")

    let onDevice = MockPanoStitcher()
    session.use(onDevice)
    XCTAssertTrue(session.stitcher === onDevice)
    XCTAssertTrue(session.stitcher.supportsEdges)
  }

  func testTheBatchRenameSheetRenamesThroughTheAppsOwnSource() async throws {
    let source = SecondAppRemoteSource(
      account: "second.test/ada", photos: ["81": Data([1]), "82": Data([2]), "83": Data([3])],
      namesOnServer: ["trip-02.dng"])
    let browse = BrowseViewModel()
    await browse.loadSource(source)
    let assets = browse.assets
    XCTAssertEqual(assets.count, 3)

    let rename = BatchRenameViewModel(assets: assets, renamingThrough: source)
    XCTAssertEqual(rename.routing, .source)
    rename.template = "trip-{n}.{ext}"
    rename.sequencePadWidth = 2
    rename.collision = .skip
    await rename.refreshPreview()
    XCTAssertEqual(rename.preview.map(\.id), assets.map(\.id), "the preview is in selection order")
    XCTAssertEqual(
      rename.preview.map(\.newFilename), ["trip-01.dng", "trip-02.dng", "trip-03.dng"])
    XCTAssertTrue(rename.canApply)

    await rename.apply()
    let results = try XCTUnwrap(rename.applyResults)
    XCTAssertEqual(results.map(\.id), assets.map(\.id), "the results are in selection order")
    XCTAssertEqual(results[0].outcome, .renamed(newFilename: "trip-01.dng"))
    XCTAssertEqual(
      results[1].outcome, .skipped(reason: "trip-02.dng already exists on the server."))
    XCTAssertEqual(results[2].outcome, .renamed(newFilename: "trip-03.dng"))
    XCTAssertEqual(
      [results[0], results[2]].map(\.outcome),
      [rename.preview[0], rename.preview[2]].map { .renamed(newFilename: $0.newFilename ?? "") },
      "what was renamed is what the preview showed")
  }

  func testARenameAnswerShortOfTheSelectionIsFilledInNotDropped() async {
    actor ForgetfulServer: ImageSource, SourceFileOperations {
      func previewRename(_ batch: SourceRenameBatch) async -> [BatchRenamePreviewItem] {
        batch.assets.dropFirst().reversed().map {
          BatchRenamePreviewItem(id: $0.id, oldFilename: $0.displayName, newFilename: "kept.dng")
        }
      }
      func rename(_ batch: SourceRenameBatch) async -> [BatchRenameApplyResult] {
        batch.assets.dropFirst().reversed().map {
          BatchRenameApplyResult(
            id: $0.id, oldFilename: $0.displayName, outcome: .renamed(newFilename: "kept.dng"))
        }
      }
      func images() async throws -> [ImageRef] { [] }
      func thumb(for ref: ImageRef) async throws -> Data? { nil }
      func preview(for ref: ImageRef) async throws -> Data? { nil }
      func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
      func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
    }
    let assets = (1...3).map { AssetRef.preview(displayName: "IMG_\($0).dng") }
    let rename = BatchRenameViewModel(assets: assets, renamingThrough: ForgetfulServer())
    await rename.apply()

    XCTAssertEqual(rename.preview.map(\.id), assets.map(\.id))
    XCTAssertNil(rename.preview[0].newFilename)
    XCTAssertNotNil(rename.preview[0].error, "the photo with no answer says so")
    XCTAssertEqual(rename.applyResults?.map(\.id), assets.map(\.id))
    guard case .failed = rename.applyResults?.first?.outcome else {
      return XCTFail("a photo the source did not answer for is a failure, not a missing row")
    }
    XCTAssertEqual(rename.applyResults?[1].outcome, .renamed(newFilename: "kept.dng"))
  }

  func testASourceThatCannotRenameLeavesTheSheetReadOnly() async {
    actor ReadOnlyServer: ImageSource {
      func images() async throws -> [ImageRef] { [] }
      func thumb(for ref: ImageRef) async throws -> Data? { nil }
      func preview(for ref: ImageRef) async throws -> Data? { nil }
      func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
      func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
    }
    let assets = [AssetRef.preview(displayName: "IMG_1.dng")]
    let rename = BatchRenameViewModel(assets: assets, renamingThrough: ReadOnlyServer())
    guard case .unsupported(let reason) = rename.routing else {
      return XCTFail("a source that does not conform cannot rename")
    }
    await rename.refreshPreview()
    XCTAssertFalse(rename.canApply, "the sheet's Rename button is off")
    XCTAssertEqual(rename.preview.first?.error, reason)
    await rename.apply()
    XCTAssertEqual(rename.applyResults?.first?.outcome, .failed(reason))
  }

  func testMaplesMoveAndTrashTypesCarryTheAppsOwnFolder() {
    let trips = SecondAppServerFolder(account: "second.test/ada", path: "/library/Trips")
    let other = SecondAppServerFolder(account: "second.test/ada", path: "/library/2026")

    XCTAssertEqual(AssetDropDestination.host(trips), .host(trips))
    XCTAssertNotEqual(AssetDropDestination.host(trips), .host(other))
    guard case .host(let dropped) = AssetDropDestination.host(trips) else { return XCTFail() }
    XCTAssertEqual(dropped.base as? SecondAppServerFolder, trips, "the app gets its own value back")

    let trash = TrashBrowserContext.host(trips, title: "Server trash")
    XCTAssertNotEqual(trash.id, TrashBrowserContext.host(other, title: "Server trash").id)
    XCTAssertEqual(trash.id, TrashBrowserContext.host(trips, title: "Renamed").id)

    struct LibraryA: Hashable, CustomStringConvertible {
      let number: Int
      var description: String { "\(number)" }
    }
    struct LibraryB: Hashable, CustomStringConvertible {
      let number: Int
      var description: String { "\(number)" }
    }
    let first = TrashBrowserContext.host(LibraryA(number: 1), title: "Trash")
    XCTAssertNotEqual(
      first.id, TrashBrowserContext.host(LibraryB(number: 1), title: "Trash").id,
      "two libraries that print alike are still two trash browsers")
    XCTAssertNotEqual(first.id, TrashBrowserContext.host(1, title: "Trash").id)
    XCTAssertNotEqual(
      TrashBrowserContext.host("local:/Photos", title: "Trash").id,
      TrashBrowserContext.local(
        libraryRoot: URL(fileURLWithPath: "/Photos"), rootBookmark: Data(), displayName: "Photos"
      ).id,
      "a host value can never pass for one of Maple's own contexts")
    XCTAssertEqual(first.id, TrashBrowserContext.host(LibraryA(number: 1), title: "Other").id)

    let report = AssetTrashItemResult(
      displayName: "91.dng",
      outcome: .trashed(destination: .host(description: "Moved to the server's trash")))
    XCTAssertEqual(
      report.outcome, .trashed(destination: .host(description: "Moved to the server's trash")))
    XCTAssertNotEqual(report.outcome, .trashed(destination: .mapleTrash))

    let rows = SecondAppFileSheets.trashRows([(91, "2026/Trip/91.dng"), (92, "92.dng")])
    XCTAssertEqual(rows.map(\.id), ["91", "92"], "a row is found again by the app's own id")
    XCTAssertEqual(rows.map(\.displayName), ["91.dng", "92.dng"])
    XCTAssertEqual(rows.first?.originalRelativePath, "2026/Trip/91.dng")

    host(SecondAppFileSheets(folder: trips, onMove: { _, _ in }))
  }

  func testRenameAndMoveAreOfferedOnlyForASourceThatCarriesThemOut() async {
    actor ReadOnlyServer: ImageSource {
      func images() async throws -> [ImageRef] { [] }
      func thumb(for ref: ImageRef) async throws -> Data? { nil }
      func preview(for ref: ImageRef) async throws -> Data? { nil }
      func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
      func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
    }
    let source = SecondAppRemoteSource(account: "second.test/ada", photos: ["95": Data([1])])
    let browse = BrowseViewModel()
    await browse.loadSource(source)

    XCTAssertTrue(SelectionFileCapability.canRenameOrMove(browse.assets, from: source))
    XCTAssertFalse(SelectionFileCapability.canRenameOrMove(browse.assets, from: ReadOnlyServer()))
    XCTAssertFalse(SelectionFileCapability.canRenameOrMove(browse.assets, from: nil))
    XCTAssertFalse(SelectionFileCapability.canRenameOrMove([], from: source))
  }

  /// Puts a view in a window and leaves it there, for a view whose work
  /// outlives the first layout. Call the result to take it down.
  private func keepOnScreen(_ view: some View) -> () -> Void {
    #if canImport(AppKit)
      let window = NSWindow(
        contentRect: CGRect(origin: .zero, size: size), styleMask: [.borderless],
        backing: .buffered, defer: false)
      window.contentView = NSHostingView(rootView: view.frame(width: size.width, height: size.height))
      window.orderBack(nil)
      return { window.orderOut(nil) }
    #elseif canImport(UIKit)
      let window = UIWindow(frame: CGRect(origin: .zero, size: size))
      window.rootViewController = UIHostingController(rootView: view)
      window.isHidden = false
      return { window.isHidden = true }
    #endif
  }

  private func host(_ view: some View, file: StaticString = #filePath, line: UInt = #line) {
    #if canImport(AppKit)
      let hosting = NSHostingView(rootView: view.frame(width: size.width, height: size.height))
      let window = NSWindow(
        contentRect: CGRect(origin: .zero, size: size), styleMask: [.borderless],
        backing: .buffered, defer: false)
      window.contentView = hosting
      window.orderBack(nil)
      // Long enough for `onAppear` and the first `task` to run, so the
      // editor builds its state and mounts the real screen.
      RunLoop.main.run(until: Date().addingTimeInterval(0.5))
      hosting.layoutSubtreeIfNeeded()
      XCTAssertEqual(hosting.fittingSize, size, file: file, line: line)
      window.orderOut(nil)
    #elseif canImport(UIKit)
      let controller = UIHostingController(rootView: view)
      controller.view.frame = CGRect(origin: .zero, size: size)
      let window = UIWindow(frame: CGRect(origin: .zero, size: size))
      window.rootViewController = controller
      window.isHidden = false
      RunLoop.main.run(until: Date().addingTimeInterval(0.5))
      controller.view.layoutIfNeeded()
      XCTAssertEqual(controller.view.bounds.size, size, file: file, line: line)
      window.isHidden = true
    #endif
  }
}
