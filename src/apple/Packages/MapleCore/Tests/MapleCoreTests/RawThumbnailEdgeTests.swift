// RawThumbnailEdgeTests.swift — a developed RAW thumbnail is the photo
// scaled down in place: no row or column shifted or repeated, and the
// fractional edge filled with the photo's own edge pixels, not clear (#6296).
//
// The photo is a gradient: red follows x, green follows y, blue is constant.
// A shifted or repeated row or column misses the expected value by a whole
// output pixel's step, and a pixel filled with clear or black loses its blue.

import CoreGraphics
import XCTest

@testable import MapleRender

final class RawThumbnailEdgeTests: XCTestCase {
  /// 256 x 170 to 100 x 67: the scaled photo is 66.4 rows tall, so the top
  /// row of the bitmap is part photo, part filled edge. Every pixel is the
  /// photo sampled where that pixel's centre lands, edges included.
  func testAGradientIsScaledWithoutShiftOrRepeatAndItsFractionalEdgeIsFilled() throws {
    let pixels = try scaledPixels(width: 256, height: 170, longEdge: 100)
    XCTAssertEqual(pixels.width, 100)
    XCTAssertEqual(pixels.height, 67)
    var worst = 0.0
    for row in 0..<pixels.height {
      let wantGreen = expectedGreen(row: row, of: pixels, sourceHeight: 170)
      for column in 0..<pixels.width {
        let wantRed = expectedRed(column: column, of: pixels, sourceWidth: 256)
        let (red, green, _) = pixels[column, row]
        worst = max(worst, abs(red - wantRed), abs(green - wantGreen))
      }
    }
    XCTAssertLessThanOrEqual(worst, 1.5, "a pixel off by \(worst) levels")
    assertOpaqueAndInOrder(pixels)
  }

  /// 2000 x 30 to 100 x 2: one and a half rows of photo.
  func testAnExtremelyWidePhotoKeepsItsGradientAndFillsItsHalfRow() throws {
    let pixels = try scaledPixels(width: 2000, height: 30, longEdge: 100)
    XCTAssertEqual(pixels.width, 100)
    XCTAssertEqual(pixels.height, 2)
    for row in 0..<pixels.height {
      for column in 0..<pixels.width {
        let wantRed = expectedRed(column: column, of: pixels, sourceWidth: 2000)
        XCTAssertEqual(pixels[column, row].red, wantRed, accuracy: 1.5)
      }
    }
    assertOpaqueAndInOrder(pixels)
  }

  /// 1 x 900 to 1 x 100: a column a ninth of a pixel wide, filled out to one.
  func testAOnePixelWidePhotoIsOneOpaqueColumn() throws {
    let pixels = try scaledPixels(width: 1, height: 900, longEdge: 100)
    XCTAssertEqual(pixels.width, 1)
    XCTAssertEqual(pixels.height, 100)
    for row in 0..<pixels.height {
      XCTAssertEqual(pixels[0, row].red, 200, accuracy: 1, "row \(row)")
    }
    assertOpaqueAndInOrder(pixels)
  }

  // MARK: - Helpers

  private static let blue = 180.0

  private struct Pixels {
    let width: Int
    let height: Int
    let scale: Double
    let bytes: [UInt8]
    let bytesPerRow: Int

    subscript(column: Int, row: Int) -> (red: Double, green: Double, blue: Double) {
      let offset = row * bytesPerRow + column * 4
      return (Double(bytes[offset]), Double(bytes[offset + 1]), Double(bytes[offset + 2]))
    }
  }

  private static func ramp(_ index: Int, _ count: Int) -> UInt8 {
    count == 1 ? 200 : UInt8((Double(index) * 255 / Double(count - 1)).rounded())
  }

  private func scaledPixels(width: Int, height: Int, longEdge: CGFloat) throws -> Pixels {
    var source = [UInt8]()
    source.reserveCapacity(width * height * 3)
    for y in 0..<height {
      for x in 0..<width {
        source += [Self.ramp(x, width), Self.ramp(y, height), UInt8(Self.blue)]
      }
    }
    let photo = MapleImageData(width: width, height: height, pixels: Data(source))
    let target = DerivativeTarget(longEdge: longEdge, quality: 0.5)
    let image = try XCTUnwrap(ThumbnailLoader.downscaledBitmap(of: photo, to: target)).image
    XCTAssertTrue([.none, .noneSkipLast, .noneSkipFirst].contains(image.alphaInfo))

    let space = try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB))
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: image.width, height: image.height, bitsPerComponent: 8,
        bytesPerRow: 0, space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    let data = try XCTUnwrap(context.data)
    let count = context.bytesPerRow * image.height
    let bytes = [UInt8](UnsafeRawBufferPointer(start: data, count: count))
    let scale = Double(longEdge) / Double(max(width, height))
    return Pixels(
      width: image.width, height: image.height, scale: scale, bytes: bytes,
      bytesPerRow: context.bytesPerRow)
  }

  /// The photo's ramp at a continuous position, clamped to its edge pixels'
  /// centres, as the scaler samples it.
  private func ramp(at position: Double, _ count: Int) -> Double {
    let centre = min(max(position, 0.5), Double(count) - 0.5) - 0.5
    return centre * 255 / Double(count - 1)
  }

  private func expectedRed(column: Int, of pixels: Pixels, sourceWidth: Int) -> Double {
    ramp(at: (Double(column) + 0.5) / pixels.scale, sourceWidth)
  }

  /// The scale is anchored at the photo's bottom-left corner, so the
  /// fractional remainder of the photo's height is the bitmap's top row.
  private func expectedGreen(row: Int, of pixels: Pixels, sourceHeight: Int) -> Double {
    let fromBottom = (Double(pixels.height - row) - 0.5) / pixels.scale
    return ramp(at: Double(sourceHeight) - fromBottom, sourceHeight)
  }

  /// Blue is the photo's own everywhere, the fractional edge included, and
  /// every row and column steps on from the one before: none is repeated.
  private func assertOpaqueAndInOrder(
    _ pixels: Pixels, file: StaticString = #filePath, line: UInt = #line
  ) {
    for row in 0..<pixels.height {
      for column in 0..<pixels.width {
        XCTAssertEqual(
          pixels[column, row].blue, Self.blue, accuracy: 1,
          "pixel \(column),\(row) is not the photo's", file: file, line: line)
      }
    }
    for row in 1..<max(pixels.height, 1) {
      XCTAssertGreaterThan(
        pixels[0, row].green, pixels[0, row - 1].green, "row \(row) repeats the one above",
        file: file, line: line)
    }
    guard pixels.width > 1 else { return }
    for column in 1..<pixels.width {
      XCTAssertGreaterThan(
        pixels[column, 0].red, pixels[column - 1, 0].red,
        "column \(column) repeats the one before", file: file, line: line)
    }
  }
}
