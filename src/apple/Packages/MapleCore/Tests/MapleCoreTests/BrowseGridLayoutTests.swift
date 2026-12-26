import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers
import XCTest

@testable import MapleCore
@testable import MapleLibrary

final class JustifiedLinesTests: XCTestCase {
  private func width(_ line: JustifiedLines.Line, _ aspects: [CGFloat]) -> CGFloat {
    aspects[line.range].reduce(0) { $0 + $1 * line.height } + 2 * CGFloat(line.range.count - 1)
  }

  /// Full lines fill the width and the last keeps the tile height.
  func testFullLinesFillTheWidth() throws {
    let aspects: [CGFloat] = [1.5, 0.67, 1.5, 1.5, 1, 0.67, 1.5]
    let lines = JustifiedLines.split(aspects, width: 1000, target: 200, gap: 2)
    for line in lines.dropLast() {
      XCTAssertTrue(abs(width(line, aspects) - 1000) < 0.01)
      XCTAssertTrue(line.height > 150 && line.height < 270)
    }
    let last = try XCTUnwrap(lines.last)
    XCTAssertTrue(last.height == 200)
    XCTAssertTrue(width(last, aspects) < 1000)
    XCTAssertTrue(lines.flatMap { Array($0.range) } == Array(0..<7))
  }

  /// A line ends where its height is nearest the tile.
  func testEndsNearestTheTile() {
    for (width, count) in [(1000.0, 5), (1090.0, 5), (1150.0, 6)] {
      let lines = JustifiedLines.split(
        Array(repeating: 1, count: 10), width: width, target: 200, gap: 0)
      XCTAssertEqual(lines.first?.range, 0..<count)
    }
  }

  /// A panorama wider than the window takes a line of its own.
  func testPanorama() {
    let lines = JustifiedLines.split([8, 1], width: 1000, target: 200, gap: 2)
    XCTAssertTrue(lines == [.init(range: 0..<1, height: 125), .init(range: 1..<2, height: 200)])
  }

}

@MainActor
final class BrowseGridLayoutTests: XCTestCase {
  private func section(_ id: String, _ count: Int, title: String = "Day") -> BrowseSection {
    BrowseSection(
      id: id, title: title, detail: "",
      assets: (0..<count).map { AssetRef(url: URL(fileURLWithPath: "/p/\(id)-\($0).jpg")) })
  }

  private func layout(
    _ sections: [BrowseSection], folded: Set<String> = [], width: CGFloat = 392,
    heading: BrowseGridMetrics.Heading = .gutter(width: 192, above: 24, label: 70),
    aspect: CGFloat = 1
  ) -> BrowseGridLayout {
    BrowseGridLayout(
      sections: sections, folded: folded,
      metrics: BrowseGridMetrics(width: width, target: 99, gap: 2, heading: heading),
      aspectOf: { _ in aspect })
  }

  /// Photos start right of the gutter and days leave a gap.
  func testGutter() {
    let placed = layout([section("a", 3), section("b", 1)])
    XCTAssertTrue(
      placed.photos.map(\.frame.origin) == [
        CGPoint(x: 192, y: 24), CGPoint(x: 293, y: 24), CGPoint(x: 192, y: 125),
        CGPoint(x: 192, y: 250),
      ])
    XCTAssertTrue(placed.headings.map(\.frame.minY) == [24, 250])
    XCTAssertTrue(placed.headings.allSatisfy { $0.frame.width == 192 })
  }

  /// A folded or short day keeps room for its label.
  func testLabelRoom() {
    XCTAssertTrue(layout([section("a", 3)], folded: ["a"]).height == 94)
    XCTAssertTrue(layout([section("a", 3)], folded: ["a"]).photos.isEmpty)
    XCTAssertTrue(layout([section("a", 1)], aspect: 10).height == 94)
  }

  /// A bar sits above full-width photos, and an untitled run has none.
  func testBar() {
    let named = layout([section("a", 1)], heading: .bar(height: 44))
    XCTAssertTrue(named.photos.first?.frame.origin == CGPoint(x: 0, y: 44))
    let untitled = layout([section("all", 1, title: "")])
    XCTAssertTrue(untitled.headings.isEmpty)
    XCTAssertTrue(untitled.photos.first?.frame.origin == .zero)
  }

  /// Up and down land on the nearest middle, across days and past folded ones.
  func testNeighbours() {
    let days = [section("a", 3), section("b", 2), section("c", 2)]
    let placed = layout(days, folded: ["b"])
    let ids = { (day: Int, photo: Int) in days[day].assets[photo].id }
    XCTAssertTrue(placed.neighbour(of: ids(0, 1), forward: true) == ids(0, 2))
    XCTAssertTrue(placed.neighbour(of: ids(0, 2), forward: true) == ids(2, 0))
    XCTAssertTrue(placed.neighbour(of: ids(2, 1), forward: false) == ids(0, 2))
    XCTAssertTrue(placed.neighbour(of: ids(0, 0), forward: false) == nil)
    XCTAssertTrue(placed.neighbour(of: ids(2, 0), forward: true) == nil)
  }

  /// Only photos near the viewport are drawn, and the kept one.
  func testWindow() {
    let day = section("a", 400)
    let placed = layout([day], heading: .bar(height: 44))
    let kept = day.assets[399].id
    let shown = placed.shown(in: 1000...1500, keeping: kept).photos
    XCTAssertTrue(shown.count < 40)
    XCTAssertTrue(shown.last?.id == kept)
    XCTAssertTrue(shown.dropLast().allSatisfy { $0.frame.maxY >= 1000 && $0.frame.minY <= 1500 })
    XCTAssertTrue(placed.shown(in: 1000...1500, keeping: nil).photos.count == shown.count - 1)
    XCTAssertTrue(layout([]).shown(in: 0...100, keeping: kept).photos.isEmpty)
  }
}

@MainActor
final class BrowseFolderPlaceTests: XCTestCase {
  private func library(_ files: [String], folders: [String] = []) throws -> URL {
    let root = FileManager.default.temporaryDirectory
      .appendingPathComponent("place-\(UUID().uuidString)", isDirectory: true)
    for folder in [""] + folders {
      try FileManager.default.createDirectory(
        at: root.appendingPathComponent(folder), withIntermediateDirectories: true)
    }
    for file in files { try Data(count: 8).write(to: root.appendingPathComponent(file)) }
    return root
  }

  /// The trail runs from the saved root to the open folder.
  func testTrail() {
    let browse = BrowseViewModel()
    XCTAssertTrue(browse.folderTrail.isEmpty)
    browse.currentFolderURL = URL(fileURLWithPath: "/var/x/Photos/2026/Lisbon")
    XCTAssertTrue(browse.folderTrail.map(\.lastPathComponent) == ["Lisbon"])
    browse.currentScopeRoot = URL(fileURLWithPath: "/private/var/x/Photos")
    XCTAssertTrue(
      browse.folderTrail.map(\.path) == [
        "/var/x/Photos", "/var/x/Photos/2026", "/var/x/Photos/2026/Lisbon",
      ])
    browse.currentScopeRoot = URL(fileURLWithPath: "/var/x/Phot")
    XCTAssertTrue(browse.folderTrail.map(\.lastPathComponent) == ["Lisbon"])
  }

  /// Tiles count their own photos, a stacked pair once, and the head all below.
  func testCounts() async throws {
    let root = try library(
      ["a/1.jpg", "a/2.dng", "a/2.jpg", "a/notes.txt", "b/c/3.jpg"], folders: ["a", "b/c", "d"])
    defer { try? FileManager.default.removeItem(at: root) }
    let browse = BrowseViewModel()
    browse.stacksRawJpegPairs = { true }
    let folders = ["a", "b", "d"].map { root.appendingPathComponent($0) }
    browse.subfolders = folders
    XCTAssertTrue(browse.holdingLabel(of: folders[0]) == nil)
    await browse.loadSubfolderCounts()
    XCTAssertTrue(folders.map(browse.holdingLabel(of:)) == ["2 photos", "Empty", "Empty"])
    XCTAssertTrue(browse.photosInsideCount == 3)
    browse.stacksRawJpegPairs = { false }
    await browse.loadSubfolderCounts()
    XCTAssertTrue(browse.holdingLabel(of: folders[0]) == "3 photos")
  }

  /// A folder that holds a panorama's originals counts them as originals.
  func testPanoramaFolderCountsOriginals() async throws {
    let root = try library(
      [
        "001_0437/PANO_0001.DNG", "001_0437/PANO_0002.DNG", "mixed/PANO_0001.DNG", "mixed/1.jpg",
        "phone/PANO_20210101_120000.jpg", "phone/PANO_20210102_120000.jpg",
      ], folders: ["001_0437", "mixed", "phone"])
    defer { try? FileManager.default.removeItem(at: root) }
    let browse = BrowseViewModel()
    let folders = ["001_0437", "mixed", "phone"].map { root.appendingPathComponent($0) }
    browse.subfolders = folders
    await browse.loadSubfolderCounts()
    XCTAssertTrue(folders.map(browse.holdingLabel(of:)) == ["2 originals", "2 photos", "2 photos"])
  }

  /// A photo's shape comes from its header, turned as it is shown.
  func testShapes() async throws {
    let root = try library([])
    defer { try? FileManager.default.removeItem(at: root) }
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: 30, height: 20, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    let image = try XCTUnwrap(context.makeImage())
    let photos = try [1, 6].map { orientation in
      let url = root.appendingPathComponent("\(orientation).jpg")
      let out = try XCTUnwrap(
        CGImageDestinationCreateWithURL(
          url as CFURL, UTType.jpeg.identifier as CFString, 1, nil))
      CGImageDestinationAddImage(
        out, image, [kCGImagePropertyOrientation: orientation] as CFDictionary)
      XCTAssertTrue(CGImageDestinationFinalize(out))
      return AssetRef(url: url)
    }
    let broken = root.appendingPathComponent("broken.jpg")
    try Data(count: 8).write(to: broken)
    let browse = BrowseViewModel()
    browse.assets = photos + [AssetRef(url: broken)]
    XCTAssertTrue(browse.assets.map(browse.aspect(of:)) == [1, 1, 1])
    await browse.loadListingFileFacts()
    XCTAssertTrue(browse.assets.map(browse.aspect(of:)) == [1.5, 20.0 / 30, 1])
    browse.listingGeneration &+= 1
    XCTAssertTrue(browse.aspect(of: photos[0]) == 1.5, "a folder listed again keeps its shapes")
  }

  /// Picks in the gutter come from the edited photos' own sidecars.
  func testPicksComeFromSidecars() async throws {
    let root = try library(["a.jpg", "b.jpg"])
    defer { try? FileManager.default.removeItem(at: root) }
    let photos = ["a.jpg", "b.jpg"].map { AssetRef(url: root.appendingPathComponent($0)) }
    let store = XMPSidecarStore(rawURL: root.appendingPathComponent("a.jpg"))
    try await store.writeConfirmed(
      model: .default, culling: CullingState(stars: 0, flag: .pick))
    let browse = BrowseViewModel()
    browse.assets = photos
    browse.arrangements[browse.arrangementKey] = BrowseArrangement(grouping: .day)
    await browse.loadListingFileFacts()
    XCTAssertTrue(browse.listingCullingRead)
    XCTAssertEqual(browse.listingFileFacts[photos[0].id]?.culling?.flag, .pick)
    XCTAssertNil(browse.listingFileFacts[photos[1].id]?.culling)
  }

  /// Down starts at the first photo, moves by lines and stops at the last.
  func testDownMovesByLines() {
    let browse = BrowseViewModel()
    browse.assets = (0..<4).map { AssetRef(url: URL(fileURLWithPath: "/p/\($0).jpg")) }
    let metrics = BrowseGridMetrics(width: 202, target: 100, gap: 2, heading: .bar(height: 44))
    XCTAssertFalse(browse.selectOnNextLine(forward: true, in: browse.assets))
    let placed = browse.gridLayout(browse.assets, sessions: [:], metrics: metrics)
    let order = placed.photos.map(\.id)
    XCTAssertTrue(browse.selectOnNextLine(forward: true, in: browse.assets))
    XCTAssertEqual(browse.selectedID, order[0])
    XCTAssertTrue(browse.selectOnNextLine(forward: true, in: browse.assets))
    XCTAssertEqual(browse.selectedID, order[2])
    XCTAssertFalse(browse.selectOnNextLine(forward: true, in: browse.assets))
  }
}
