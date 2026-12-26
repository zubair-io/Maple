import CryptoKit
import XCTest

@testable import MapleDJI

final class TIFFPayloadTests: XCTestCase {
  private func fixture() -> Data {
    let tags: [(UInt16, UInt16, UInt32, [UInt8])] = [
      (256, 4, 1, .le32(2)), (257, 4, 1, .le32(2)), (258, 3, 1, .le16(16) + [0, 0]),
      (259, 3, 1, .le16(1) + [0, 0]), (262, 3, 1, .le16(32803) + [0, 0]),
      (273, 4, 1, .le32(182)), (277, 3, 1, .le16(1) + [0, 0]),
      (278, 4, 1, .le32(2)), (279, 4, 1, .le32(8)),
      (33421, 3, 2, [2, 0, 2, 0]), (33422, 1, 4, [0, 1, 1, 2]),
      (50706, 1, 4, [1, 4, 0, 0]), (50707, 1, 4, [1, 1, 0, 0]),
      (50717, 4, 1, .le32(65535)),
    ]
    let entries = tags.flatMap { tag, type, count, value -> [UInt8] in
      .le16(tag) + .le16(type) + .le32(count) + value
    }
    return Data(
      [0x49, 0x49, 42, 0] + [UInt8].le32(8) + .le16(UInt16(tags.count)) + entries + [0, 0, 0, 0] + [
        16, 0, 32, 0, 48, 0, 64, 0,
      ])
  }

  func testCompleteAndTruncatedImageStrips() throws {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: url) }
    let data = fixture()
    XCTAssertEqual(data.count, 190)
    try data.write(to: url)
    XCTAssertNoThrow(try TIFFPayloadValidator.validate(url))
    try data.dropLast().write(to: url)
    XCTAssertThrowsError(try TIFFPayloadValidator.validate(url))
  }

  func testDJIOriginalReceiptHashesTheOriginalBytes() async throws {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: url) }
    let bytes = fixture()
    try bytes.write(to: url)
    let receipt = try await DJIOriginalTransfer().inspect(url)
    XCTAssertEqual(receipt.bytes, Int64(bytes.count))
    XCTAssertEqual(receipt.width, 2)
    XCTAssertEqual(receipt.height, 2)
    XCTAssertEqual(
      receipt.sha256, SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined())
    XCTAssertEqual(try Data(contentsOf: url), bytes)
  }

  func testCyclicDirectoryIsRejected() throws {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: url) }
    var bytes = fixture()
    bytes.replaceSubrange(178..<182, with: [UInt8].le32(8))
    try bytes.write(to: url)
    XCTAssertThrowsError(try TIFFPayloadValidator.validate(url))
  }
}
