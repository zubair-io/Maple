import CoreGraphics
import Foundation
import Metal
import QuartzCore
import Testing

@testable import MapleRender

/// The Rust photo grid (#6600) through the real C ABI, drawing into an
/// offscreen CAMetalLayer: tiles are asked for, kept, drawn and scrolled.
@MainActor
struct RustGridSurfaceTests {
  private func makeGrid() throws -> RustGridSurface {
    let layer = CAMetalLayer()
    layer.device = MTLCreateSystemDefaultDevice()
    let grid = try #require(
      RustGridSurface(layer: layer, screenSize: CGSize(width: 1920, height: 1080)))
    grid.resize(CGSize(width: 1200, height: 800), scale: 2)
    return grid
  }

  private func requests(_ grid: RustGridSurface) -> [Int] {
    Array(sequence(state: grid) { $0.nextRequest() })
  }

  @Test func asksForVisibleTilesFirstAndDrawsDeliveredOnes() throws {
    let grid = try makeGrid()
    grid.setItems(folders: 0, photos: 700)
    #expect(grid.cell == 320)
    #expect(grid.contentHeight > 800)
    let first = requests(grid)
    #expect(first.first == 0)
    #expect(!first.isEmpty)
    let tile = [UInt8](repeating: 128, count: grid.cell * grid.cell * 4)
    #expect(first.allSatisfy { grid.deliver($0, rgba: tile) })
    #expect(grid.render())
    #expect(!grid.render())
  }

  @Test func redrawsInTheOtherTheme() throws {
    let grid = try makeGrid()
    #expect(grid.render())
    #expect(!grid.render())
    grid.setLight(true)
    #expect(grid.render())
    #expect(!grid.render())
  }

  @Test func refusesTilesOfTheWrongSize() throws {
    let grid = try makeGrid()
    grid.setItems(folders: 0, photos: 10)
    let id = try #require(grid.nextRequest())
    #expect(!grid.deliver(id, rgba: [0, 0, 0, 255]))
  }

  @Test func scrollsAndSelects() throws {
    let grid = try makeGrid()
    grid.setItems(folders: 0, photos: 700)
    grid.scroll = 5_000
    #expect(grid.scroll == 5_000)
    let after = requests(grid)
    #expect(after.first.map { $0 > 0 } == true)
    grid.scroll = 0
    #expect(grid.click(at: CGPoint(x: 20, y: 20)) == 0)
    #expect(grid.moveSelection(columns: 1, rows: 0) == 1)
    grid.scroll = -50
    #expect(grid.scroll == 0)
  }

  @Test func selectingAFarTileScrollsItIntoView() throws {
    let grid = try makeGrid()
    grid.setItems(folders: 0, photos: 700)
    #expect(grid.select(650) == 650)
    #expect(grid.scroll > 0)
    #expect(grid.select(700) == nil)
    #expect(grid.select(-1) == nil)
  }

  @Test func centreCropsAWideImageToASquareTile() throws {
    let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
    let context = try #require(
      CGContext(
        data: nil, width: 300, height: 100, bitsPerComponent: 8, bytesPerRow: 0, space: space,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
    context.setFillColor(CGColor(red: 1, green: 0, blue: 0, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: 100, height: 100))
    context.setFillColor(CGColor(red: 0, green: 0, blue: 1, alpha: 1))
    context.fill(CGRect(x: 100, y: 0, width: 200, height: 100))
    let image = try #require(context.makeImage())
    let tile = try #require(RustGridSurface.tile(from: image, side: 64))
    #expect(tile.count == 64 * 64 * 4)
    let centre = (32 * 64 + 32) * 4
    #expect(tile[centre] < 10 && tile[centre + 2] > 245)
  }
}
