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
    host(SecondAppBadgedGrid(items: items))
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
    XCTAssertFalse(session.stitchBlockedByMemory, "one byte of memory does not refuse a server stitch")

    let frames = (0..<3).map { AssetRef.preview(displayName: "IMG_\($0).dng") }
    let result = try await stitcher.stitch(
      assets: frames, options: .default, alignment: nil, maxCanvasPixels: nil, progress: { _, _ in })
    XCTAssertEqual(
      result.hostResult as? SecondAppPanoStitcher.Stored, SecondAppPanoStitcher.Stored(serverID: 71))

    let onDevice = MockPanoStitcher()
    session.use(onDevice)
    XCTAssertTrue(session.stitcher === onDevice)
    XCTAssertTrue(session.stitcher.supportsEdges)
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
