import XCTest

@testable import MapleDJI

final class DJICompositeManifestTests: XCTestCase {
  private struct Fixture: Decodable {
    let recordHex: String
    let chunkHex: String
    let expectedPath: String
  }

  private func fixture() throws -> Fixture {
    let url = try XCTUnwrap(
      Bundle.module.url(forResource: "mavic4-manifest", withExtension: "json"))
    return try JSONDecoder().decode(Fixture.self, from: Data(contentsOf: url))
  }

  func testVariableRecordUsesNominalAllocationAndExplicitOriginalPath() throws {
    let sample = try fixture()
    var manifest = DJIManifest(sequence: 13)
    try manifest.accept([UInt8].hex(sample.chunkHex))
    let photo = try XCTUnwrap(manifest.photos().first)
    XCTAssertEqual(photo.handle, 0x4004_0010)
    XCTAssertEqual(photo.storage, 1)
    XCTAssertEqual(photo.listedBytes, 100_000_000)
    XCTAssertEqual(photo.path, sample.expectedPath)
    XCTAssertEqual(photo.stem, "DJI_20000101000000_0001_D")
  }

  func testASizeThatLooksLikeARecordStartIsNotOne() throws {
    var record = [UInt8].hex(try fixture().recordHex)
    record.replaceSubrange(4..<8, with: [0x19, 0x06, 0x00, 0x01])
    let photo = try XCTUnwrap(DJICompositeManifest.photos(bytes: record, count: 1).first)
    XCTAssertEqual(photo.listedBytes, 0x0100_0619)
  }

  func testRejectsTruncationUnsafePathsAndCrossRecordConfusion() throws {
    let record = [UInt8].hex(try fixture().recordHex)
    var unsafe = record
    unsafe[31] = 0x2e
    var mismatch = record
    mismatch[219] = 0x58
    var truncated = record
    truncated[26] = 255
    var duplicatePath = record
    duplicatePath.replaceSubrange(100..<144, with: record[25..<69])
    for corrupt in [unsafe, mismatch, truncated, duplicatePath, Array(record.prefix(50))] {
      XCTAssertThrowsError(try DJICompositeManifest.photos(bytes: corrupt, count: 1))
    }
    XCTAssertThrowsError(try DJICompositeManifest.photos(bytes: record + record, count: 2))
    var missingName = record
    missingName[217] = 0
    var other = record
    other.replaceSubrange(8..<12, with: [UInt8].le32(0x4004_0020))
    XCTAssertThrowsError(try DJICompositeManifest.photos(bytes: missingName + other, count: 2))
  }

  func testNonRawGroupMayHaveZeroSizeButDNGMustHaveBytes() throws {
    var record = [UInt8].hex(try fixture().recordHex)
    record.replaceSubrange(4..<8, with: [0, 0, 0, 0])
    XCTAssertThrowsError(try DJICompositeManifest.photos(bytes: record, count: 1))
    record[16] = 4
    record.replaceSubrange(245..<248, with: Array("JPG".utf8))
    XCTAssertTrue(try DJICompositeManifest.photos(bytes: record, count: 1).isEmpty)
    let catalogue = try DJICompositeManifest.catalogue(bytes: record, count: 1)
    XCTAssertEqual(catalogue.cursor, 0x4004_0010)
  }

  func testPaginationIncludesNonRawRecordsAndPanoramaSourcePaths() throws {
    let record = [UInt8].hex(try fixture().recordHex)
    var video = record
    video[16] = 3
    video.replaceSubrange(8..<12, with: [UInt8].le32(0x4004_0001))
    video.replaceSubrange(245..<248, with: Array("MP4".utf8))
    let catalogue = try DJICompositeManifest.catalogue(bytes: record + video, count: 2)
    XCTAssertEqual(catalogue.photos.count, 1)
    XCTAssertEqual(catalogue.cursor, 0x4004_0001)
    XCTAssertNoThrow(
      try DJIMedia.originalURL(
        path: "DCIM/PANORAMA/100_0001/DJI_0001.DNG", storage: 1))
  }

  func testAJPEGOnlyPhotoIsListedAndAStitchedPanoramaIsNot() throws {
    var record = [UInt8].hex(try fixture().recordHex)
    record.replaceSubrange(245..<248, with: Array("JPG".utf8))
    record[16] = 0
    let photo = try XCTUnwrap(DJICompositeManifest.photos(bytes: record, count: 1).first)
    XCTAssertEqual(photo.format, .jpeg)
    XCTAssertTrue(photo.path.hasSuffix(".JPG"))
    record[16] = 4
    XCTAssertTrue(try DJICompositeManifest.photos(bytes: record, count: 1).isEmpty)
  }
}
