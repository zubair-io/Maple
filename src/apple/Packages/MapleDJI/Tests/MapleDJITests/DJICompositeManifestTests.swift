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

  func testAPageWithNothingReadableIsNotAnEmptyOne() throws {
    let record = [UInt8].hex(try fixture().recordHex)
    var unsafe = record
    unsafe[31] = 0x2e
    XCTAssertThrowsError(try DJICompositeManifest.photos(bytes: unsafe, count: 1))
    XCTAssertThrowsError(
      try DJICompositeManifest.photos(bytes: Array(record.prefix(30)), count: 1))
  }

  func testAnOddRecordIsSkippedAndCountedAndTheRestStay() throws {
    let record = [UInt8].hex(try fixture().recordHex)
    var other = record
    other.replaceSubrange(8..<12, with: [UInt8].le32(0x4004_0020))
    var mismatch = record
    mismatch[219] = 0x58
    var truncated = record
    truncated[26] = 255
    var missingName = record
    missingName[217] = 0
    var empty = record
    empty.replaceSubrange(4..<8, with: [0, 0, 0, 0])
    var noHandle = record
    noHandle.replaceSubrange(8..<12, with: [0, 0, 0, 0])
    for odd in [mismatch, truncated, missingName, empty, noHandle] {
      for bytes in [odd + other, other + odd] {
        let page = try DJICompositeManifest.catalogue(bytes: bytes, count: 2)
        XCTAssertEqual(page.photos.map(\.handle), [0x4004_0020])
        XCTAssertEqual(page.unreadCount, 1)
        XCTAssertEqual(page.unreadSample, odd)
        XCTAssertTrue(page.handles.contains(0x4004_0020))
      }
    }
    var unsafe = record
    unsafe[31] = 0x2e
    let page = try DJICompositeManifest.catalogue(bytes: other + unsafe, count: 2)
    XCTAssertEqual(page.photos.count, 1)
    XCTAssertEqual(page.unreadCount, 1, "a record whose start is not known still counts")
  }

  func testADamagedNeighbourDoesNotTakeAGoodPhotoWithIt() throws {
    let record = [UInt8].hex(try fixture().recordHex)
    var damaged = record
    damaged[18] = 0
    let page = try DJICompositeManifest.catalogue(bytes: record + damaged, count: 2)
    XCTAssertEqual(page.photos.count, 1)
    XCTAssertEqual(page.unreadCount, 1)
  }

  func testAnUnreadRecordsNumberDoesNotSkipPages() throws {
    let record = [UInt8].hex(try fixture().recordHex)
    var odd = record
    odd.replaceSubrange(8..<12, with: [UInt8].le32(0x4000_0005))
    odd[219] = 0x58
    let page = try DJICompositeManifest.catalogue(bytes: record + odd, count: 2)
    XCTAssertEqual(page.handles, [0x4004_0010])
  }

  func testTheSameFileTwiceIsOnePhotoAndHidesNothing() throws {
    let record = [UInt8].hex(try fixture().recordHex)
    let page = try DJICompositeManifest.catalogue(bytes: record + record, count: 2)
    XCTAssertEqual(page.photos.count, 1)
    XCTAssertEqual(page.unreadCount, 0)
  }

  func testAPhotoKeptAsBothIsListedByItsDNG() throws {
    var jpeg = [UInt8].hex(try fixture().recordHex)
    jpeg[16] = 0
    jpeg.replaceSubrange(245..<248, with: Array("JPG".utf8))
    let name = Array("DJI_20000101000000_0001_D.DNG".utf8)
    let both = jpeg + [0x0d, UInt8(name.count)] + name + [0]
    let photos = try DJICompositeManifest.photos(bytes: both, count: 1)
    XCTAssertEqual(photos.map(\.format), [.dng])
    let raw = [UInt8].hex(try fixture().recordHex)
    let apart = try DJICompositeManifest.photos(bytes: jpeg + raw, count: 2)
    XCTAssertEqual(apart.map(\.format), [.jpeg, .dng], "one number for two files")
  }

  func testAPageIsReadByItsRecordsWhateverSizeItDeclares() throws {
    let record = [UInt8].hex(try fixture().recordHex)
    let payload = [UInt8].le16(13) + .le32(0) + .le32(1) + .le32(9_000) + record
    var manifest = DJIManifest(sequence: 13)
    try manifest.accept([0x4a, 1] + .le16(UInt16(payload.count + 4) | 0x1000) + payload)
    XCTAssertEqual(try manifest.photos().count, 1)
  }

  func testDetailsToPassOnHideWhenAPictureWasTaken() {
    let masked = DJIListReport.masked([1, 2] + Array("DJI_20260309_1".utf8) + [0, 0x39])
    XCTAssertEqual(masked, "0102" + "444a495f30303030303030305f30" + "0039")
    let named = DJIListReport.masked(record: [1, 2, 3, 4, 5] + Array("DCIM/Anna_2/a.JPG".utf8))
    let shown = "DCIM/xxxx_0/x.JPG".utf8.map { String(format: "%02x", $0) }.joined()
    XCTAssertEqual(named, "0000000005" + shown)
  }

  func testAFinishedPanoramaMayHaveNoSize() throws {
    var record = [UInt8].hex(try fixture().recordHex)
    record.replaceSubrange(4..<8, with: [0, 0, 0, 0])
    record[16] = 4
    record.replaceSubrange(245..<248, with: Array("JPG".utf8))
    let page = try DJICompositeManifest.catalogue(bytes: record, count: 1)
    XCTAssertTrue(page.photos.isEmpty)
    XCTAssertEqual(page.unreadCount, 0)
    XCTAssertEqual(page.handles, [0x4004_0010])
  }

  func testPaginationIncludesNonRawRecordsAndPanoramaSourcePaths() throws {
    let record = [UInt8].hex(try fixture().recordHex)
    var video = record
    video[16] = 3
    video.replaceSubrange(8..<12, with: [UInt8].le32(0x4004_0001))
    video.replaceSubrange(245..<248, with: Array("MP4".utf8))
    let catalogue = try DJICompositeManifest.catalogue(bytes: record + video, count: 2)
    XCTAssertEqual(catalogue.photos.count, 1)
    XCTAssertEqual(catalogue.handles.min(), 0x4004_0001)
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

  /// A panorama the drone made no picture of. What is not text, and not needed
  /// to read it, is zeroed.
  private static let unfinishedPanorama: [UInt8] =
    [0, 0, 0, 0] + .le32(6_000_000) + .le32(0x4004_0030) + [0, 0, 0, 0, 0x1d, 0xdf, 0x19, 6]
    + [0, 0, 0, 0, 0, 0x1a, 38, 0, 0, 0, 1] + Array("DCIM/PANORAMA/000_0000/PANO_0000".utf8)
    + [UInt8](repeating: 0, count: 100) + [0x0d, 25] + Array("DJI_00000000000000_0000_D".utf8)
    + [0]

  func testAPanoramaWithNoFinishedPictureIsReadAsOne() throws {
    let photo = [UInt8].hex(try fixture().recordHex)
    let page = try DJICompositeManifest.catalogue(
      bytes: photo + Self.unfinishedPanorama, count: 2)
    XCTAssertEqual(page.unreadCount, 0)
    XCTAssertEqual(page.photos.count, 1)
    XCTAssertEqual(page.panoramas.map(\.folder), ["DCIM/PANORAMA/000_0000/"])
    XCTAssertNil(page.panoramas.first?.finished)
    XCTAssertTrue(page.handles.contains(0x4004_0030), "its number counts for the next page")
  }

  func testAFinishedPictureNamesItsPanorama() throws {
    var record = [UInt8].hex(try fixture().recordHex)
    record[16] = 4
    record.replaceSubrange(245..<248, with: Array("JPG".utf8))
    let page = try DJICompositeManifest.catalogue(bytes: record, count: 1)
    let camera = page.panoramas.first?.finished?.path.split(separator: "/")[1].suffix(3)
    XCTAssertEqual(
      page.panoramas.map(\.folder), ["DCIM/PANORAMA/\(try XCTUnwrap(camera))_0001/"])
    let renamed = DJIListedPanorama(
      finished: DJIPhoto(id: 1, listedBytes: 1, originalPath: "DCIM/Lake/a.JPG", format: .jpeg))
    XCTAssertNil(renamed.folder)
  }

  func testAFinishedPictureWithNoKnownPlaceIsStillAPicture() throws {
    var record = [UInt8].hex(try fixture().recordHex)
    record[16] = 4
    record.replaceSubrange(245..<248, with: Array("JPG".utf8))
    let text = Array("DJI_20000101000000".utf8)
    for start in record.indices.dropLast(text.count)
    where Array(record[start..<(start + text.count)]) == text {
      record.replaceSubrange(start..<(start + 4), with: Array("DJX_".utf8))
    }
    let page = try DJICompositeManifest.catalogue(bytes: record, count: 1)
    XCTAssertEqual(page.photos.count, 1)
    XCTAssertEqual(page.panoramas.map(\.folder), [nil], "so the folders are searched as well")
  }

  func testAVideoThatCannotBeReadIsCountedAndHoldsUpNoPage() throws {
    let photo = [UInt8].hex(try fixture().recordHex)
    var video = photo
    video[16] = 3
    video[219] = 0x58
    let page = try DJICompositeManifest.catalogue(bytes: photo + video, count: 2)
    XCTAssertEqual(page.unreadCount, 1)
    XCTAssertEqual(page.unreadSample, video)
    XCTAssertEqual(page.unreadVideos, 1)
    XCTAssertEqual(page.handles.count, 1)
    video.replaceSubrange(8..<12, with: [UInt8].le32(0x4004_0002))
    let next = try DJICompositeManifest.catalogue(bytes: photo + video, count: 2)
    XCTAssertEqual(next.handles.min(), 0x4004_0002, "the next page starts after it")
  }

  /// A video as a Mavic 4 Pro lists it. Its name and times are zeroed.
  private static let video =
    [UInt8].hex(
      "00000000053c8425100004403700061003ff190600000015011a2c000000014443494d2f444a495f"
        + "3030302f444a495f30303030303030303030303030305f303030305f44001b0e0000000401000301"
        + "03020312131d1c000000a6210000997d020038e65a25000000008768582500000000") + [0x0d, 29]
    + Array("DJI_00000000000000_0000_D.MP4".utf8)

  func testAVideoIsListedWithItsLengthSizeAndPicture() throws {
    let page = try DJICompositeManifest.catalogue(bytes: Self.video, count: 1)
    let video = try XCTUnwrap(page.videos.first)
    XCTAssertTrue(page.photos.isEmpty)
    XCTAssertEqual(page.unreadCount, 0)
    XCTAssertEqual(video.path, "DCIM/DJI_000/DJI_00000000000000_0000_D.MP4")
    XCTAssertEqual(video.seconds, 55)
    XCTAssertEqual(video.bytes, 629_423_109)
    XCTAssertEqual(video.picture, 0x2558_6887..<(0x2558_6887 + 0x27d99))
    XCTAssertTrue(video.isMeasured)
    XCTAssertEqual(page.kinds, ["1:3.MP4": 1])
  }

  func testAVideoWhosePictureCannotBePlacedIsStillListed() throws {
    var record = Self.video
    record.replaceSubrange(84..<88, with: [UInt8].le32(0xffff_fff0))
    let odd = try DJICompositeManifest.catalogue(bytes: record, count: 1)
    XCTAssertNil(odd.videos.first?.picture)
    XCTAssertEqual(odd.videos.first?.isMeasured, false)
  }

  func testAVideoOver4GBDoesNotPassForMeasured() throws {
    var record = Self.video
    record.replaceSubrange(4..<8, with: [UInt8].le32(1_000))
    let page = try DJICompositeManifest.catalogue(bytes: record, count: 1)
    XCTAssertEqual(page.videos.first?.isMeasured, false)
  }
}
