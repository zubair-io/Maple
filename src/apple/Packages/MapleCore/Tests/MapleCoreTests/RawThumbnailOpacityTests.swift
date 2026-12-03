import CoreImage
import ImageIO
import XCTest

@testable import MapleRender

final class RawThumbnailOpacityTests: XCTestCase {
  func testScaledRawThumbnailKeepsItsDimensionsAndColorThroughTheEdge() throws {
    let image = makeImage(width: 900, height: 600)
    let data = try XCTUnwrap(
      ThumbnailLoader.encodeThumbnail(image, ctx: CIContext(), targetLongEdge: 512))
    try assertOpaqueThumbnail(data, width: 512, height: 342)
  }

  func testRawThumbnailEncodedFromSiblingBitmapIsOpaque() throws {
    let image = makeImage(width: 600, height: 900)
    let target = DerivativeTarget(longEdge: 512, quality: 0.5)
    let bitmap = try XCTUnwrap(ThumbnailLoader.downscaledBitmap(of: image, to: target))
    let data = try XCTUnwrap(bitmap.encode())
    try assertOpaqueThumbnail(data, width: 342, height: 512)
  }

  func testSmallRawThumbnailKeepsItsNativeDimensions() throws {
    let image = makeImage(width: 48, height: 32)
    let data = try XCTUnwrap(
      ThumbnailLoader.encodeThumbnail(image, ctx: CIContext(), targetLongEdge: 512))
    try assertOpaqueThumbnail(data, width: 48, height: 32)
  }

  private let rgb: [UInt8] = [51, 153, 230]

  private func makeImage(width: Int, height: Int) -> MapleImageData {
    let bytes = Array(repeating: rgb, count: width * height).flatMap { $0 }
    return MapleImageData(width: width, height: height, pixels: Data(bytes))
  }

  private func assertOpaqueThumbnail(_ data: Data, width: Int, height: Int) throws {
    let source = try XCTUnwrap(CGImageSourceCreateWithData(data as CFData, nil))
    let properties = try XCTUnwrap(CGImageSourceCopyPropertiesAtIndex(source, 0, nil))
    let metadata = properties as NSDictionary
    XCTAssertNotEqual(metadata[kCGImagePropertyHasAlpha] as? Bool, true)
    let image = try XCTUnwrap(CGImageSourceCreateImageAtIndex(source, 0, nil))
    XCTAssertEqual(image.width, width)
    XCTAssertEqual(image.height, height)
    XCTAssertTrue([.none, .noneSkipLast, .noneSkipFirst].contains(image.alphaInfo))

    let space = try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB))
    let bitmap = try XCTUnwrap(
      CGContext(
        data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
        space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    bitmap.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
    let pixels = try XCTUnwrap(bitmap.data).assumingMemoryBound(to: UInt8.self)
    let center = (height / 2) * bitmap.bytesPerRow + (width / 2) * 4
    let edges = [
      (width / 2) * 4,
      (height - 1) * bitmap.bytesPerRow + (width / 2) * 4,
      (height / 2) * bitmap.bytesPerRow,
      (height / 2) * bitmap.bytesPerRow + (width - 1) * 4,
    ]
    for (channel, expected) in rgb.enumerated() {
      XCTAssertEqual(Double(pixels[center + channel]), Double(expected), accuracy: 12)
      for edge in edges {
        XCTAssertEqual(
          Double(pixels[edge + channel]), Double(pixels[center + channel]), accuracy: 6)
      }
    }
  }
}
