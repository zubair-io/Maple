import CoreGraphics
import Foundation
import ImageIO
import Metal
import QuartzCore
import Testing

@testable import MapleRender

/// Pinch to zoom (#6876) through the real C ABI.
@MainActor
struct RustGridZoomTests {
  private let middle = CGPoint(x: 195, y: 400)

  private func makeGrid(photos: Int = 900) throws -> RustGridSurface {
    let layer = CAMetalLayer()
    layer.device = MTLCreateSystemDefaultDevice()
    let grid = try #require(
      RustGridSurface(layer: layer, screenSize: CGSize(width: 900, height: 900)))
    grid.setSpacing(columns: 3, gap: 2, padding: 2, radius: 4)
    grid.resize(CGSize(width: 390, height: 844), scale: 2)
    grid.setItems(folders: 0, photos: photos)
    return grid
  }

  private func pinch(_ grid: RustGridSurface, scale: CGFloat) {
    #expect(grid.pinchBegin(at: middle))
    for step in 1...20 {
      let part = pow(scale, CGFloat(step) / 20)
      grid.pinchMove(to: middle, scale: part, time: Double(step) / 60)
      grid.advance(by: 1 / 60)
    }
    grid.pinchEnd(time: 10)
  }

  private func settle(_ grid: RustGridSurface) {
    for _ in 0..<400 where grid.isZooming { grid.advance(by: 1 / 120) }
    #expect(!grid.isZooming)
  }

  @Test func pinchingOutOpensWholePhotosAndAsksForThem() throws {
    let grid = try makeGrid()
    grid.scroll = 5_000
    pinch(grid, scale: 4)
    #expect(grid.takeMoved())
    #expect(!grid.takeMoved())
    settle(grid)
    #expect(grid.columns == 1)
    #expect(grid.zoom == 0)
    #expect(abs(grid.visualOffset - grid.offset) < 0.01)

    let index = try #require(grid.nextWholeRequest())
    let photo = RustGridPhoto(width: 4, height: 2, rgba: [UInt8](repeating: 128, count: 32))
    #expect(grid.deliverWhole(index, photo, isSharp: false))
    #expect(grid.deliverWhole(index, photo, isSharp: true))
    #expect(!grid.deliverWhole(index, photo, isSharp: true))
    #expect(grid.render())
  }

  @Test func pinchingInShowsMoreColumnsAndTheLevelComesBack() throws {
    let grid = try makeGrid()
    grid.scroll = 5_000
    pinch(grid, scale: 0.55)
    settle(grid)
    #expect(grid.columns == 5)
    let again = try makeGrid()
    again.zoom = grid.zoom
    #expect(again.columns == 5)
    again.zoom = RustGridSurface.ownZoom
    #expect(again.columns == 3)
  }

  @Test func aSlowWholePhotoLeavesItsPlaceToTheNext() throws {
    let grid = try makeGrid()
    grid.zoom = 0
    let first = [grid.nextWholeRequest(), grid.nextWholeRequest()].compactMap { $0 }
    #expect(first.count == 2)
    #expect(grid.nextWholeRequest() == nil)
    grid.waitWhole(first[0])
    #expect(grid.nextWholeRequest() != nil)
    grid.scroll = 60_000
    #expect(grid.nextWholeDropped() != nil)
  }

  @Test func aStepGoesOneLevel() throws {
    let grid = try makeGrid()
    grid.zoomStep(1)
    settle(grid)
    #expect(grid.columns == 5)
  }

  @Test func anEmptyGridDoesNotPinch() throws {
    #expect(try !makeGrid(photos: 0).pinchBegin(at: middle))
  }

  @Test func decodesAPhotoWholeAndNoLargerThanAsked() throws {
    let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
    let context = try #require(
      CGContext(
        data: nil, width: 64, height: 32, bitsPerComponent: 8, bytesPerRow: 0, space: space,
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    context.setFillColor(CGColor(srgbRed: 1, green: 0, blue: 0, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: 64, height: 32))
    let data = NSMutableData()
    let file = try #require(
      CGImageDestinationCreateWithData(data, "public.png" as CFString, 1, nil))
    CGImageDestinationAddImage(file, try #require(context.makeImage()), nil)
    #expect(CGImageDestinationFinalize(file))
    let photo = try #require(RustGridPhoto(data: data as Data, side: 16))
    #expect((photo.width, photo.height) == (16, 8))
    #expect(photo.rgba.count == 16 * 8 * 4)
    #expect(Array(photo.rgba.prefix(4)) == [255, 0, 0, 255])
    #expect(RustGridPhoto(data: Data([1, 2, 3]), side: 16) == nil)
  }
}
