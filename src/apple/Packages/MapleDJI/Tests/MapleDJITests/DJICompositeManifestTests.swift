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
    XCTAssertEqual(photo.dngPath, sample.expectedPath)
    XCTAssertEqual(photo.stem, "DJI_20000101000000_0001_D")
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
    XCTAssertEqual(catalogue.panoramas.map(\.id), [0x4004_0010])
    XCTAssertEqual(catalogue.panoramas.first?.name, "DJI_20000101000000_0001_D")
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
    XCTAssertTrue(catalogue.panoramas.isEmpty)
    XCTAssertNoThrow(
      try DJIMedia.originalURL(
        path: "DCIM/PANORAMA/100_0001/DJI_0001.DNG", storage: 1))
  }

  func testPanoramaFramesUsePathsWhenGroupHandlesAreShared() throws {
    var record = [UInt8].hex(try fixture().recordHex)
    record.replaceSubrange(8..<12, with: [UInt8].le32(1))
    var next = record
    next.replaceSubrange(8..<12, with: [UInt8].le32(2))
    let marker = Array("_0001_D".utf8)
    for index in 0..<(next.count - marker.count)
    where Array(next[index..<(index + marker.count)]) == marker {
      next.replaceSubrange(index..<(index + marker.count), with: Array("_0002_D".utf8))
    }
    let catalogue = try DJICompositeManifest.catalogue(
      bytes: record + next, count: 2, panoramaParent: 0x4004_0010)
    XCTAssertEqual(catalogue.photos.count, 2)
    XCTAssertEqual(Set(catalogue.photos.map(\.id)).count, 2)
    XCTAssertEqual(Set(catalogue.photos.map(\.handle)).count, 1)
    XCTAssertTrue(catalogue.photos.allSatisfy { $0.storage == 1 && $0.handle == 0x4004_0010 })
    XCTAssertThrowsError(
      try DJICompositeManifest.catalogue(
        bytes: record + record, count: 2, panoramaParent: 0x4004_0010))
  }

  func testPanoramaJPEGAndSourceJPEGKeepTheirExplicitPaths() throws {
    var record = [UInt8].hex(try fixture().recordHex)
    record[16] = 4
    record.replaceSubrange(245..<248, with: Array("JPG".utf8))
    let top = try DJICompositeManifest.catalogue(bytes: record, count: 1)
    let photo = try XCTUnwrap(top.panoramas.first?.photo)
    XCTAssertEqual(photo.format, .jpeg)
    XCTAssertTrue(photo.path.hasSuffix(".JPG"))
    let children = try DJICompositeManifest.catalogue(
      bytes: record, count: 1, panoramaParent: 0x4004_0010)
    XCTAssertTrue(children.panoramas.isEmpty)
    XCTAssertEqual(children.photos.first, photo)
    XCTAssertNil(top.panoramas.first?.sourceCount)
    record[70] = 0x1b
    record.replaceSubrange(71..<75, with: [UInt8].le32(12))
    record[83] = 0x1d
    record[112] = 3
    record[114] = 2
    record[118] = 5
    record[119] = 4
    record.replaceSubrange(120..<122, with: [UInt8].le16(0x4001))
    XCTAssertEqual(
      try DJICompositeManifest.catalogue(bytes: record, count: 1).panoramas.first?.sourceCount, 1)
  }
}
