import CryptoKit
import ImageIO
import XCTest

@testable import MapleDJI

final class JPEGOriginalTests: XCTestCase {
  private func jpeg() throws -> Data {
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: 4, height: 2, bitsPerComponent: 8, bytesPerRow: 16,
        space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    context.setFillColor(CGColor(red: 0.3, green: 0.6, blue: 0.1, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: 4, height: 2))
    let image = try XCTUnwrap(context.makeImage())
    let bytes = try XCTUnwrap(CFDataCreateMutable(nil, 0))
    let destination = try XCTUnwrap(
      CGImageDestinationCreateWithData(bytes, "public.jpeg" as CFString, 1, nil))
    CGImageDestinationAddImage(destination, image, nil)
    XCTAssertTrue(CGImageDestinationFinalize(destination))
    return bytes as Data
  }

  func testJPEGIsCopiedAndHashedWithoutReplacingDNGValidation() async throws {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: url) }
    let bytes = try jpeg()
    try bytes.write(to: url)
    let transfer = DJIOriginalTransfer()
    let receipt = try await transfer.inspect(url, format: .jpeg)
    XCTAssertEqual(receipt.format, .jpeg)
    XCTAssertEqual(receipt.width, 4)
    XCTAssertEqual(receipt.height, 2)
    XCTAssertEqual(receipt.bytes, Int64(bytes.count))
    XCTAssertEqual(
      receipt.sha256, SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined())
    XCTAssertEqual(try Data(contentsOf: url), bytes)
    do {
      _ = try await transfer.inspect(url, format: .dng)
      XCTFail("JPEG must not satisfy a DNG request")
    } catch { XCTAssertTrue(error is ProbeFailure) }
    try bytes.dropLast(2).write(to: url)
    do {
      _ = try await transfer.inspect(url, format: .jpeg)
      XCTFail("Truncated JPEG accepted")
    } catch { XCTAssertTrue(error is ProbeFailure) }
    let withTrailer = bytes + Data(repeating: 0, count: 3905)
    try withTrailer.write(to: url)
    let panorama = try await transfer.inspect(url, format: .jpeg)
    XCTAssertEqual(panorama.bytes, Int64(withTrailer.count))
    XCTAssertEqual(
      panorama.sha256, SHA256.hash(data: withTrailer).map { String(format: "%02x", $0) }.joined())
    XCTAssertEqual(try Data(contentsOf: url), withTrailer)
    let truncatedWithEmbeddedEOI =
      Data([0xff, 0xd8, 0xff, 0xe1, 0, 4, 0xff, 0xd9]) + bytes.dropFirst(2).dropLast(2)
    try truncatedWithEmbeddedEOI.write(to: url)
    do {
      _ = try await transfer.inspect(url, format: .jpeg)
      XCTFail("Embedded thumbnail EOI must not validate a truncated primary image")
    } catch { XCTAssertTrue(error is ProbeFailure) }
  }

  func testOriginalURLsRequireExplicitMatchingFormat() throws {
    let path = "DCIM/DJI_001/DJI_20000101000000_0001_D.JPG"
    XCTAssertThrowsError(try DJIMedia.originalURL(path: path, storage: 1))
    let url = try DJIMedia.originalURL(path: path, storage: 1, format: .jpeg)
    XCTAssertEqual(
      URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.last?.value, path)
    XCTAssertThrowsError(
      try DJIMedia.originalURL(path: "DCIM/../secret.JPG", storage: 1, format: .jpeg))
  }
}
