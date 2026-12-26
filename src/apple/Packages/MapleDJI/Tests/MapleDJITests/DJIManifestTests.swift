import XCTest

@testable import MapleDJI

final class DJIManifestTests: XCTestCase {
  private func chunk(
    _ index: UInt32, final: Bool, bytes: [UInt8], count: UInt32 = 1, total: UInt32 = 102
  ) -> [UInt8] {
    let payload =
      [UInt8].le16(13) + .le32(index)
      + (index == 0 ? .le32(count) + .le32(total) : []) + bytes
    return [0x4a, 1] + .le16(UInt16(payload.count + 4) | (final ? 0x1000 : 0)) + payload
  }

  func testOutOfOrderChunksAndInternalStorage() throws {
    let id: UInt32 = (1 << 30) | (100 << 16) | 42
    let record = [UInt8].le32(0) + .le32(100_000_000) + .le32(id) + [UInt8](repeating: 0, count: 82)
    var manifest = DJIManifest(sequence: 13)
    try manifest.accept(chunk(1, final: true, bytes: Array(record.dropFirst(40))))
    XCTAssertFalse(manifest.complete)
    XCTAssertThrowsError(try manifest.photos())
    try manifest.accept(chunk(0, final: false, bytes: Array(record.prefix(40))))
    XCTAssertTrue(manifest.complete)
    let photo = try XCTUnwrap(manifest.photos().first)
    XCTAssertEqual(photo.storage, 1)
    XCTAssertEqual(photo.dngPath, "DCIM/100MEDIA/DJI_0042.DNG")
  }

  func testDynamicStrideAndEmptyCatalogue() throws {
    let record =
      [UInt8].le32(0) + .le32(500) + .le32((100 << 16) | 7) + [UInt8](repeating: 0, count: 55)
    var manifest = DJIManifest(sequence: 13)
    try manifest.accept(chunk(0, final: true, bytes: record, total: 75))
    XCTAssertEqual(try manifest.photos().count, 1)
    var empty = DJIManifest(sequence: 13)
    try empty.accept(chunk(0, final: true, bytes: [], count: 0, total: 8))
    XCTAssertEqual(try empty.photos(), [])
  }

  func testConflictingDuplicateAndDeclaredSizeMismatch() throws {
    var manifest = DJIManifest(sequence: 13)
    let first = chunk(0, final: true, bytes: [UInt8](repeating: 0, count: 94))
    try manifest.accept(first)
    try manifest.accept(first)
    XCTAssertThrowsError(
      try manifest.accept(chunk(0, final: true, bytes: [UInt8](repeating: 1, count: 94))))
    var truncated = DJIManifest(sequence: 13)
    try truncated.accept(chunk(0, final: true, bytes: [0, 1]))
    XCTAssertThrowsError(try truncated.photos())
  }

  func testCapturedListQuery() {
    XCTAssertEqual(
      DJIMedia.listQuery(sequence: 12, cursor: 1),
      [UInt8].hex("4a0021100c0000000000010000002d000d0100ffffffffffffffff000100000000"))
    XCTAssertEqual(
      DJIMedia.transfer(sequence: 12, release: true), [UInt8].hex("4a040e100c000000000001000000"))
  }

  func testPanoramaChildRequestUsesNative33ByteFormat() {
    let query = DJIMedia.listQuery(sequence: 21, cursor: 0x4004_0010, panoramaChildren: true)
    XCTAssertEqual(query.count, 33)
    XCTAssertEqual(query.u16(4), 21)
    XCTAssertEqual(query.u32(10), 0x4004_0010)
    XCTAssertEqual(query.u16(14), 45)
    XCTAssertEqual(query[16], 0x10)
    XCTAssertEqual(
      query, [UInt8].hex("4a002110150000000000100004402d001000000000000000000000000100000000"))
    var ordinary = DJIMedia.listQuery(sequence: 21, cursor: 0x4004_0010)
    ordinary[16] = 0x10
    ordinary.replaceSubrange(17..<27, with: [UInt8](repeating: 0, count: 10))
    XCTAssertEqual(query, ordinary)
  }

  func testParameterRejectionFromOwnerRecordingIsMatchedToItsRequest() {
    let reply = DJIFrame(
      sender: 1, receiver: 2, sequence: 123, flags: 0xc0, set: 0, command: 0x26, payload: [0xd6])
    XCTAssertEqual(DJIMedia.listRejection(reply, requestSequence: 123), 0xd6)
    let received = DJIFrame.scan(reply.bytes).filter(DJIMedia.isListResponse)
    XCTAssertEqual(
      received.count, 1, "List routing must retain command ACKs before cancellation frames")
    XCTAssertEqual(
      received.first.flatMap { DJIMedia.listRejection($0, requestSequence: 123) }, 0xd6)
    XCTAssertNil(DJIMedia.listRejection(reply, requestSequence: 124))
    let ok = DJIFrame(
      sender: 1, receiver: 2, sequence: 123, flags: 0xc0, set: 0, command: 0x26, payload: [0])
    XCTAssertNil(DJIMedia.listRejection(ok, requestSequence: 123))
  }
}
