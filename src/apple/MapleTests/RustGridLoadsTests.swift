// RustGridLoadsTests.swift — photos that are slow, fail or never answer must
// not keep the Rust grid's other tiles from loading (#6860).

import MapleCanvasUI
import MapleLibrary
import MapleRender
import QuartzCore
import UniformTypeIdentifiers
import XCTest
import os

@testable import Maple
@testable import MapleLibraryUI

@MainActor
final class RustGridLoadsTests: XCTestCase {
  /// Answers thumbnails as each test says, and remembers what was asked.
  private final class Photos: Sendable {
    enum Answer { case picture, empty, never }
    private struct State {
      var answers: [String: Answer] = [:]
      var asked: [String] = []
      var left: Set<String> = []
    }
    private let state = OSAllocatedUnfairLock(initialState: State())
    private let picture: Data
    let standIn: Bool

    init(standIn: Bool = false) throws {
      self.standIn = standIn
      let context = CGContext(
        data: nil, width: 8, height: 8, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
      let out = NSMutableData()
      let file = CGImageDestinationCreateWithData(out, UTType.jpeg.identifier as CFString, 1, nil)!
      CGImageDestinationAddImage(file, context.makeImage()!, nil)
      XCTAssertTrue(CGImageDestinationFinalize(file))
      picture = out as Data
    }

    func set(_ answer: Answer, for names: some Sequence<String>) {
      state.withLock { for name in names { $0.answers[name] = answer } }
    }
    var asked: [String] { state.withLock { $0.asked } }
    var left: Set<String> { state.withLock { $0.left } }

    func answer(_ source: ThumbnailSource, showStandIn: (Data) async -> Void) async -> Data? {
      let name = source.localAssetURL?.lastPathComponent ?? ""
      let answer = state.withLock { state in
        state.asked.append(name)
        return state.answers[name] ?? .picture
      }
      if standIn { await showStandIn(picture) }
      switch answer {
      case .picture: return picture
      case .empty: return nil
      case .never:
        try? await Task.sleep(for: .seconds(600))
        state.withLock { _ = $0.left.insert(name) }
        return nil
      }
    }
  }

  private let viewport = CGSize(width: 390, height: 844)
  /// All within the first screen and the page below it, three across.
  private let wantedAtTop = 40

  private func names(_ range: Range<Int>) -> [String] { range.map { "\($0).dng" } }

  private func assets(_ range: Range<Int>, folder: String = "a") -> [AssetRef] {
    names(range).map { AssetRef(url: URL(fileURLWithPath: "/tmp/rust-loads/\(folder)/\($0)")) }
  }

  private func makeGrid(_ photos: Photos, showing assets: [AssetRef]) -> (
    feeder: RustGridFeeder, loads: RustGridLoads
  ) {
    let loads = RustGridLoads(
      fetch: { await photos.answer($0, showStandIn: $1) },
      pause: { _ in try await Task.sleep(for: .milliseconds(5)) })
    let wholes = RustGridWholes(
      small: { source, _ in await photos.answer(source) { _ in } }, large: { _, _ in nil })
    let feeder = RustGridFeeder(loads: loads, wholes: wholes)
    feeder.setSpacing(RustGridSpacing(columns: 3, gap: 2, padding: 2, radius: 4))
    feeder.show(folders: [], photos: assets, source: nil, selectedID: nil)
    feeder.attach(to: CAMetalLayer(), screenSize: CGSize(width: 900, height: 900))
    feeder.grid?.resize(viewport, scale: 2)
    return (feeder, loads)
  }

  /// Runs frames until `isDone`.
  private func run(
    _ feeder: RustGridFeeder, _ what: String, for limit: TimeInterval = 10,
    until isDone: () -> Bool
  ) async {
    let end = Date().addingTimeInterval(limit)
    while !isDone() {
      guard Date() < end else { return XCTFail("still waiting: \(what)") }
      feeder.tick()
      try? await Task.sleep(for: .milliseconds(4))
    }
  }

  func testPhotosThatNeverAnswerDoNotStopTheOthers() async throws {
    let photos = try Photos()
    photos.set(.never, for: names(0..<30))
    let (feeder, loads) = makeGrid(photos, showing: assets(0..<wantedAtTop))
    await run(feeder, "every other photo") {
      loads.count == 30 && photos.asked.count == self.wantedAtTop
    }
  }

  func testAPhotoThatFailsAtFirstAppearsLater() async throws {
    let photos = try Photos()
    photos.set(.empty, for: names(0..<20))
    let (feeder, loads) = makeGrid(photos, showing: assets(0..<20))
    await run(feeder, "several tries") { photos.asked.count > 100 }
    XCTAssertEqual(loads.count, 20)
    photos.set(.picture, for: names(0..<20))
    await run(feeder, "all photos") { loads.count == 0 }
  }

  func testScrollingAwayStopsTheLoadsAndComingBackStartsThemAgain() async throws {
    let photos = try Photos()
    photos.set(.never, for: names(0..<48))
    let (feeder, loads) = makeGrid(photos, showing: assets(0..<3_000))
    await run(feeder, "the first loads") { photos.asked.count >= 16 }
    let first = Set(photos.asked)
    feeder.grid?.scroll = 40_000
    await run(feeder, "the new screen") { loads.count == 0 }
    await run(feeder, "the old loads to stop") { first.isSubset(of: photos.left) }
    photos.set(.picture, for: names(0..<48))
    feeder.grid?.scroll = 0
    await run(feeder, "the first screen") {
      loads.count == 0 && photos.asked.filter { $0 == "0.dng" }.count == 2
    }
  }

  func testAnotherFolderLoadsWhileTheFirstNeverAnswers() async throws {
    let photos = try Photos()
    photos.set(.never, for: names(0..<40))
    let (feeder, loads) = makeGrid(photos, showing: assets(0..<40))
    await run(feeder, "the stuck folder") { photos.asked.count >= 16 }
    let change = feeder.show(
      folders: [], photos: assets(100..<140, folder: "b"), source: nil, selectedID: nil)
    XCTAssertEqual(change, .startedOver)
    await run(feeder, "the other folder", for: 1) { loads.count == 0 }
  }

  /// A download that finishes lists the folder again with new photo ids.
  func testTheSameFolderListedAgainKeepsItsTilesAndLoads() async throws {
    let photos = try Photos()
    photos.set(.never, for: names(5..<10))
    let (feeder, loads) = makeGrid(photos, showing: assets(0..<20))
    await run(feeder, "all but the slow ones") { loads.count == 5 && photos.asked.count == 20 }
    feeder.grid?.scroll = 30
    let again = assets(0..<21)
    XCTAssertEqual(
      feeder.show(folders: [], photos: again, source: nil, selectedID: nil), .kept)
    await run(feeder, "the new photo") { loads.count == 5 && photos.asked.count == 21 }
    XCTAssertEqual(photos.asked.last, "20.dng", "nothing else is loaded twice")
    XCTAssertEqual(feeder.grid?.scroll, 30)
    XCTAssertTrue(photos.left.isEmpty, "the slow ones go on")
  }

  /// The Mac grid opens the highlighted photo on Return by its place.
  func testAPhotoIsFoundAgainAfterTheOrderChanges() async throws {
    let (feeder, _) = makeGrid(try Photos(), showing: assets(0..<6))
    let key = feeder.key(at: 1)
    XCTAssertNotNil(key)
    XCTAssertEqual(
      feeder.show(folders: [], photos: assets(0..<6).reversed(), source: nil, selectedID: nil),
      .kept)
    XCTAssertEqual(feeder.index(ofKey: key), 4)
    feeder.show(folders: [], photos: assets(2..<6), source: nil, selectedID: nil)
    XCTAssertNil(feeder.index(ofKey: key), "a photo that is filtered out")
  }

  func testAPhotoChangedOnDiskIsLoadedAgainWhenItsFolderIs() async throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(
      "changed-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let urls = names(0..<6).map { folder.appendingPathComponent($0) }
    for url in urls { try Data([1]).write(to: url) }
    let photos = try Photos()
    let (feeder, loads) = makeGrid(photos, showing: urls.map { AssetRef(url: $0) })
    await run(feeder, "all photos") { loads.count == 0 && photos.asked.count == 6 }
    XCTAssertEqual(feeder.grid?.select(2), 2)

    try Data([1, 2]).write(to: urls[2])
    try Data([3]).write(to: urls[4].deletingPathExtension().appendingPathExtension("xmp"))
    feeder.show(
      folders: [], photos: urls.map { AssetRef(url: $0) }, source: nil, selectedID: nil)
    await run(feeder, "the changed photos") { loads.count == 0 && photos.asked.count == 8 }
    XCTAssertEqual(Set(photos.asked.suffix(2)), ["2.dng", "4.dng"])
    XCTAssertEqual(
      feeder.grid?.moveSelection(columns: 0, rows: 0), 2, "the changed photo stays selected")
  }

  /// A second frame in a refresh has no drawable to go to and holds up the
  /// main thread.
  func testARefreshDrawsOnceHoweverOftenItScrolls() async throws {
    let photos = try Photos()
    let (feeder, loads) = makeGrid(photos, showing: assets(0..<300))
    await run(feeder, "the first screen") { loads.count == 0 && photos.asked.count > 16 }
    feeder.tick()
    let before = feeder.framesDrawn
    for refresh in 1...10 {
      feeder.grid?.scroll = CGFloat(refresh * 20)
      feeder.scrolled()
      feeder.grid?.scroll = CGFloat(refresh * 20 + 5)
      feeder.scrolled()
      feeder.tick()
      try await Task.sleep(for: .milliseconds(17))
    }
    // A refresh is left out when the display has not caught up.
    let drawn = feeder.framesDrawn - before
    XCTAssertTrue((5...10).contains(drawn), "\(drawn) frames for 10 refreshes")
    for _ in 1...2 { feeder.tick() }
    XCTAssertGreaterThan(feeder.framesDrawn - before, drawn, "the last position is drawn too")
  }

  func testTheStandInIsShownWhileTheSharpTileIsOnItsWay() async throws {
    let photos = try Photos(standIn: true)
    photos.set(.never, for: names(0..<1))
    let (feeder, loads) = makeGrid(photos, showing: assets(0..<1))
    await run(feeder, "the load") { photos.asked.count == 1 }
    await run(feeder, "the stand-in to be handed over") { loads.standInsShown == 1 }
    XCTAssertEqual(loads.count, 1)
  }

  func testComingBackFromTheBackgroundGoesOnLoading() async throws {
    let photos = try Photos()
    let (feeder, loads) = makeGrid(photos, showing: assets(0..<40))
    feeder.tick()
    // No frames are drawn in the background, but answers keep arriving.
    try await Task.sleep(for: .milliseconds(300))
    await run(feeder, "all photos") { loads.count == 0 }
    XCTAssertEqual(photos.asked.count, 40)
  }

  func testAFolderShowsItsNameUntilItIsCounted() async throws {
    let (feeder, loads) = makeGrid(try Photos(), showing: [])
    let folders = ["one", "two"].map { URL(fileURLWithPath: "/tmp/rust-loads/\($0)") }
    feeder.show(folders: folders, photos: [], source: nil, selectedID: nil)
    await run(feeder, "both names") { loads.standInsShown == 2 }
    XCTAssertEqual(loads.count, 2)
    feeder.folderHoldings = [folders[0]: "3 photos"]
    await run(feeder, "the counted folder") { loads.count == 1 }
    feeder.folderHoldings = [folders[0]: "3 photos", folders[1]: "Empty"]
    await run(feeder, "the other folder") { loads.count == 0 }
  }

  func testAFoldersTileSaysWhatItHolds() async throws {
    let folder = URL(fileURLWithPath: "/tmp/rust-loads/one")
    let tile = { (holding: String?) in
      await RustGridFolderTile.rgba(for: folder, holding: holding, side: 180, colorScheme: .dark)
    }
    let uncounted = await tile(nil)
    let counted = await tile("3 photos")
    XCTAssertNotNil(counted)
    XCTAssertNotEqual(uncounted, counted)
  }
}
