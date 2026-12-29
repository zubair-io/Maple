// RustGridWholesTests.swift — the large photos of the Rust grid's largest
// zoom (#6876): quick stand-ins first, slow ones never in the way, and the
// reader's level handed back to the host.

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
final class RustGridWholesTests: XCTestCase {
  private final class Asked: Sendable {
    private let names = OSAllocatedUnfairLock(initialState: [String]())
    func add(_ source: ThumbnailSource) {
      let name = source.localAssetURL?.lastPathComponent ?? ""
      names.withLock { $0.append(name) }
    }
    var all: [String] { names.withLock { $0 } }
  }

  private func picture(width: Int, height: Int) throws -> Data {
    let space = try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB))
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
        space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    let out = NSMutableData()
    let file = try XCTUnwrap(
      CGImageDestinationCreateWithData(out, UTType.jpeg.identifier as CFString, 1, nil))
    CGImageDestinationAddImage(file, try XCTUnwrap(context.makeImage()), nil)
    XCTAssertTrue(CGImageDestinationFinalize(file))
    return out as Data
  }

  private func makeFeeder(_ wholes: RustGridWholes, small: Data) -> RustGridFeeder {
    let feeder = RustGridFeeder(loads: RustGridLoads(fetch: { _, _ in small }), wholes: wholes)
    feeder.setSpacing(RustGridSpacing(columns: 3, gap: 2, padding: 2, radius: 4))
    feeder.show(
      folders: [],
      photos: (0..<40).map { AssetRef(url: URL(fileURLWithPath: "/tmp/rust-wholes/\($0).dng")) },
      source: nil, selectedID: nil)
    feeder.attach(to: CAMetalLayer(), screenSize: CGSize(width: 900, height: 900))
    feeder.grid?.resize(CGSize(width: 390, height: 844), scale: 2)
    return feeder
  }

  private func run(_ feeder: RustGridFeeder, _ what: String, until isDone: () -> Bool) async {
    let end = Date().addingTimeInterval(10)
    while !isDone() {
      guard Date() < end else { return XCTFail("still waiting: \(what)") }
      feeder.tick()
      try? await Task.sleep(for: .milliseconds(4))
    }
  }

  func testOnlyTheLargestZoomLoadsLargePhotos() async throws {
    let asked = Asked()
    let data = try picture(width: 30, height: 20)
    let wholes = RustGridWholes(
      small: { _, _ in data },
      large: { source, _ in
        asked.add(source)
        return data
      })
    let feeder = makeFeeder(wholes, small: data)
    for _ in 0..<20 { feeder.tick() }
    XCTAssertTrue(asked.all.isEmpty)
    feeder.setZoom(0)
    await run(feeder, "the photos on screen") { asked.all.count >= 4 && wholes.count == 0 }
    // Two load at once, and either may ask first.
    XCTAssertTrue(["0.dng", "1.dng"].contains(asked.all.first))
    XCTAssertEqual(Set(asked.all).count, asked.all.count, "nothing is loaded twice")
  }

  func testPhotosThatNeverAnswerDoNotStopTheOthers() async throws {
    let asked = Asked()
    let data = try picture(width: 30, height: 20)
    let wholes = RustGridWholes(
      small: { _, _ in data },
      large: { source, _ in
        asked.add(source)
        let name = source.localAssetURL?.lastPathComponent
        if name == "0.dng" || name == "1.dng" { try? await Task.sleep(for: .seconds(600)) }
        return data
      })
    let feeder = makeFeeder(wholes, small: data)
    feeder.setZoom(0)
    await run(feeder, "the others") { asked.all.count >= 4 && wholes.count == 2 }
    feeder.teardown()
    XCTAssertEqual(wholes.count, 0)
  }

  func testAPinchHandsItsLevelToTheHostOnceItRests() async throws {
    let data = try picture(width: 30, height: 20)
    let feeder = makeFeeder(
      RustGridWholes(small: { _, _ in data }, large: { _, _ in data }), small: data)
    var levels: [CGFloat] = []
    feeder.onZoom = { levels.append($0) }
    let grid = try XCTUnwrap(feeder.grid)
    XCTAssertTrue(grid.pinchBegin(at: CGPoint(x: 195, y: 400)))
    grid.pinchMove(to: CGPoint(x: 195, y: 400), scale: 4, time: 0)
    feeder.tick()
    XCTAssertTrue(levels.isEmpty)
    grid.pinchEnd(time: 1)
    await run(feeder, "the grid to rest") { !levels.isEmpty }
    XCTAssertEqual(levels, [0])
    feeder.setZoom(0)
    XCTAssertFalse(grid.isZooming)
  }
}
