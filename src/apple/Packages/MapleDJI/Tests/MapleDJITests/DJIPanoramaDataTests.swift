import XCTest

@testable import MapleDJI

final class DJIPanoramaDataTests: XCTestCase {
  func testStandardOriginalChildMatchesNativeWireLayout() {
    // #5877: libcross_playback PHOTO_ORIGIN -> datatype 0 retains child index;
    // libsdk_jni 0x24c9b58 has the same wire layout for ORIGIN and PANO.
    let request = DJIPanoramaData.request(
      sequence: 17, parent: 0x4004_0010, subIndex: 1, kind: .original)
    XCTAssertEqual(
      request,
      [UInt8].hex(
        "4a204010110000000000100004400100000100000000ffffffff00000000000000000000000000000000000000000000010b0000000100010900000000000000"
      ))
  }

  func testNativeRequestAndSelectiveAcknowledgement() {
    let request = DJIPanoramaData.request(sequence: 17, parent: 0x4004_0010, subIndex: 1)
    XCTAssertEqual(request.count, 64)
    XCTAssertEqual(Array(request.prefix(10)), [UInt8].hex("4a204010110000000000"))
    XCTAssertEqual(request.u32(10), 0x4004_0010)
    XCTAssertEqual(request.u16(14), 1)
    XCTAssertEqual(request[16], 5)
    XCTAssertEqual(request[17], 1)
    XCTAssertEqual(request.u32(22), .max)
    XCTAssertEqual(request[48], 1)
    XCTAssertEqual(request.u32(49), 11)
    XCTAssertEqual(request.u16(53), 1)
    XCTAssertEqual(request[55], 1)
    XCTAssertEqual(request.u32(56), 9)
    XCTAssertEqual(DJIPanoramaData.close(sequence: 17), [UInt8].hex("4a240e1011000000000001000000"))
    let ack = DJIPanoramaData.ack(sequence: 17, next: 2, pending: [3, 5, 6])
    XCTAssertEqual(ack.u16(2), 0x1000 | 31)
    XCTAssertEqual(ack.u32(10), 2)
    XCTAssertEqual(ack[14], 2)
    XCTAssertEqual(Array(ack.dropFirst(15)), [UInt8].hex("02000000010000000400000001000000"))
  }

  private func chunk(_ index: UInt32, final: Bool, bytes: [UInt8]) -> [UInt8] {
    let body =
      index == 0 ? [UInt8].le32(0) + .le32(21) + .le32(0) + [2] + bytes + [0xaa, 0xbb] : bytes
    return [0x4a, 0x21] + .le16(UInt16(10 + body.count) | (final ? 0x1000 : 0))
      + .le16(17) + .le32(index) + body
  }

  func testFileCompletenessRequiresContiguousIndicesAndExactSize() async throws {
    let file = DJIPanoramaFile(sequence: 17)
    let last = chunk(2, final: true, bytes: [7, 8])
    let waiting = try await file.accept(last)
    XCTAssertFalse(waiting.complete)
    let first = try await file.accept(chunk(0, final: false, bytes: [1, 2, 3]))
    XCTAssertEqual(first.total, 8)
    XCTAssertEqual(first.bytes, 3, "The byte22 suffix trim must not consume the first data bytes")
    XCTAssertFalse(first.complete)
    let complete = try await file.accept(chunk(1, final: false, bytes: [4, 5, 6]))
    XCTAssertTrue(complete.complete)
    XCTAssertEqual(complete.bytes, 8)
    let duplicate = try await file.accept(last)
    XCTAssertEqual(duplicate.bytes, 8)
    await file.discard()
    let truncated = DJIPanoramaFile(sequence: 17)
    do {
      _ = try await truncated.accept(chunk(0, final: true, bytes: [1, 2, 3]))
      XCTFail("Short final data must not be accepted")
    } catch { XCTAssertTrue(error is ProbeFailure) }
    await truncated.discard()
  }
}
