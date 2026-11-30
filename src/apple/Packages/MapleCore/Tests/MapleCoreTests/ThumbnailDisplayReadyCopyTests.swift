// ThumbnailDisplayReadyCopyTests — #6287: grid thumbnails are copied into a
// plain 8-bit bitmap after decode, so Core Animation has no AVIF reader to
// decode the file again at first draw. The copy must show the same pixels in
// the same colour space and orientation, and must leave 16-bit images alone.

import CoreGraphics
import ImageIO
import UniformTypeIdentifiers
import XCTest

@testable import MapleCore
@testable import MapleRender

final class ThumbnailDisplayReadyCopyTests: XCTestCase {

  func testAGridThumbnailKeepsEveryPixelOfTheDecodedAVIF() throws {
    let avif = try encoded(
      gradient(width: 96, height: 64, space: CGColorSpace.sRGB), as: ThumbnailEncoder.uti)
    let imageIODecode = try XCTUnwrap(
      imageIOThumbnail(avif), "ImageIO could not decode the AVIF it just encoded")

    let grid = try XCTUnwrap(ThumbnailDecoder.decodeSync(avif))

    XCTAssertEqual(
      grid.bitmapInfo.rawValue & CGBitmapInfo.byteOrderMask.rawValue,
      CGBitmapInfo.byteOrder32Little.rawValue, "the grid must get the copy, not ImageIO's image")
    XCTAssertEqual(grid.width, imageIODecode.width)
    XCTAssertEqual(grid.height, imageIODecode.height)
    XCTAssertEqual(grid.colorSpace?.name, imageIODecode.colorSpace?.name)
    XCTAssertEqual(try rgbaPixels(grid), try rgbaPixels(imageIODecode))
  }

  /// ImageIO's AVIF writer drops the orientation tag, so a JPEG stands in for
  /// a rotated camera preview.
  func testARotatedSourceIsStillTurnedUpright() throws {
    let jpeg = try encoded(
      gradient(width: 96, height: 64, space: CGColorSpace.sRGB),
      as: UTType.jpeg.identifier as CFString, orientation: .right)
    let imageIODecode = try XCTUnwrap(imageIOThumbnail(jpeg))

    let grid = try XCTUnwrap(ThumbnailDecoder.decodeSync(jpeg))

    XCTAssertEqual(grid.width, 64)
    XCTAssertEqual(grid.height, 96)
    XCTAssertEqual(try rgbaPixels(grid), try rgbaPixels(imageIODecode))
  }

  func testAWideGamutImageKeepsItsColourSpace() throws {
    let p3 = try gradient(width: 32, height: 24, space: CGColorSpace.displayP3)

    let copy = try XCTUnwrap(ThumbnailDecoder.displayReadyCopy(of: p3))

    XCTAssertEqual(copy.colorSpace?.name, CGColorSpace.displayP3)
    XCTAssertEqual(
      try rgbaPixels(copy, in: CGColorSpace.displayP3),
      try rgbaPixels(p3, in: CGColorSpace.displayP3))
  }

  func testASixteenBitImageIsLeftAsItIs() throws {
    let deep = try XCTUnwrap(
      CGContext(
        data: nil, width: 8, height: 8, bitsPerComponent: 16, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.displayP3)!,
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
          | CGBitmapInfo.byteOrder16Little.rawValue)
    ).makeImage()

    XCTAssertNil(ThumbnailDecoder.displayReadyCopy(of: try XCTUnwrap(deep)))
  }

  func testATranslucentPremultipliedImageKeepsEveryPixel() throws {
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: 16, height: 16, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
    for x in 0..<16 {
      context.setFillColor(CGColor(red: 0.9, green: 0.4, blue: 0.1, alpha: CGFloat(x) / 15))
      context.fill(CGRect(x: x, y: 0, width: 1, height: 16))
    }
    let translucent = try XCTUnwrap(context.makeImage())

    let copy = try XCTUnwrap(ThumbnailDecoder.displayReadyCopy(of: translucent))

    XCTAssertEqual(try rgbaPixels(copy), try rgbaPixels(translucent))
  }

  func testAnOpaqueStraightAlphaImageKeepsEveryByte() throws {
    let straight = try straightAlpha(width: 8, height: 8, pixel: [200, 100, 50, 255])

    let copy = try XCTUnwrap(ThumbnailDecoder.displayReadyCopy(of: straight))

    XCTAssertEqual(try rgbaPixels(copy), try rgbaPixels(straight))
  }

  func testATranslucentStraightAlphaImageDrawsTheSameAsTheOriginal() throws {
    let straight = try straightAlpha(width: 8, height: 8, pixel: [200, 100, 50, 128])

    let copy = try XCTUnwrap(ThumbnailDecoder.displayReadyCopy(of: straight))

    XCTAssertEqual(try rgbaPixels(copy), try rgbaPixels(straight))
  }

  private func straightAlpha(width: Int, height: Int, pixel: [UInt8]) throws -> CGImage {
    let bytes = Data((0..<(width * height)).flatMap { _ in pixel })
    return try XCTUnwrap(
      CGImage(
        width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
        bytesPerRow: width * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.last.rawValue),
        provider: try XCTUnwrap(CGDataProvider(data: bytes as CFData)), decode: nil,
        shouldInterpolate: false, intent: .defaultIntent))
  }

  private func gradient(width: Int, height: Int, space name: CFString) throws -> CGImage {
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: name)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    for x in 0..<width {
      for y in 0..<height {
        context.setFillColor(
          CGColor(
            red: CGFloat(x) / CGFloat(width), green: CGFloat(y) / CGFloat(height),
            blue: CGFloat((x * 7 + y * 13) % 256) / 255, alpha: 1))
        context.fill(CGRect(x: x, y: y, width: 1, height: 1))
      }
    }
    return try XCTUnwrap(context.makeImage())
  }

  private func encoded(
    _ image: CGImage, as type: CFString, orientation: CGImagePropertyOrientation = .up
  ) throws -> Data {
    let output = NSMutableData()
    let destination = try XCTUnwrap(CGImageDestinationCreateWithData(output, type, 1, nil))
    CGImageDestinationAddImage(
      destination, image,
      [kCGImagePropertyOrientation: orientation.rawValue] as CFDictionary)
    XCTAssertTrue(CGImageDestinationFinalize(destination), "encode failed")
    return output as Data
  }

  private func imageIOThumbnail(_ data: Data) -> CGImage? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
    let options: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceThumbnailMaxPixelSize: ThumbnailDecoder.maxPixelSize,
      kCGImageSourceCreateThumbnailWithTransform: true,
      kCGImageSourceShouldCacheImmediately: true,
    ]
    return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
  }

  private func rgbaPixels(
    _ image: CGImage, in name: CFString = CGColorSpace.sRGB
  ) throws -> [UInt8] {
    var pixels = [UInt8](repeating: 0, count: image.width * image.height * 4)
    try pixels.withUnsafeMutableBytes { buffer in
      let context = try XCTUnwrap(
        CGContext(
          data: buffer.baseAddress, width: image.width, height: image.height,
          bitsPerComponent: 8, bytesPerRow: image.width * 4, space: CGColorSpace(name: name)!,
          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
      context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    }
    return pixels
  }
}
