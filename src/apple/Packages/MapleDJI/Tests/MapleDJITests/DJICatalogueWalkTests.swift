import XCTest

@testable import MapleDJI

final class DJICatalogueWalkTests: XCTestCase {
  func testFreshShortPageContinuesAndCursorDoesNotSkipBoundaryIndex() throws {
    var walk = DJICatalogueWalk(storage: 1)
    let a = DJIPhoto(id: 0x4000_0010, listedBytes: 100, originalPath: "DCIM/DJI_001/A.DNG")
    let first = DJICatalogue(
      photos: [a], panoramas: [], cursor: a.handle,
      recordCount: 1, handles: [a.handle])
    XCTAssertFalse(try walk.accept(first))
    XCTAssertEqual(walk.cursor, 0x4000_0010)
    let b = DJIPhoto(id: 0x4000_0009, listedBytes: 100, originalPath: "DCIM/DJI_001/B.DNG")
    let second = DJICatalogue(
      photos: [a, b], panoramas: [], cursor: b.handle,
      recordCount: 2, handles: [a.handle, b.handle])
    XCTAssertFalse(try walk.accept(second))
    let boundary = DJICatalogue(
      photos: [b], panoramas: [], cursor: b.handle,
      recordCount: 1, handles: [b.handle])
    XCTAssertTrue(try walk.accept(boundary))
    XCTAssertEqual(walk.photos.count, 2)
  }

  func testFullDuplicatePageIsNotReportedAsACompleteCatalogue() throws {
    var walk = DJICatalogueWalk(storage: 1)
    let page = DJICatalogue(
      photos: [], panoramas: [], cursor: 0x4000_0010,
      recordCount: 45, handles: [0x4000_0010])
    XCTAssertFalse(try walk.accept(page))
    XCTAssertThrowsError(try walk.accept(page))
  }
}
