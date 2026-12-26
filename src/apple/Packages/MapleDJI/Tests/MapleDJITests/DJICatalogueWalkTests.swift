import XCTest

@testable import MapleDJI

final class DJICatalogueWalkTests: XCTestCase {
  func testFreshShortPageContinuesAndCursorDoesNotSkipBoundaryIndex() throws {
    var walk = DJICatalogueWalk(storage: 1)
    let a = DJIPhoto(id: 0x4000_0010, listedBytes: 100, originalPath: "DCIM/DJI_001/A.DNG")
    let first = DJICatalogue(
      photos: [a],
      recordCount: 1, handles: [a.handle])
    XCTAssertFalse(try walk.accept(first))
    XCTAssertEqual(walk.cursor, 0x4000_0010)
    let b = DJIPhoto(id: 0x4000_0009, listedBytes: 100, originalPath: "DCIM/DJI_001/B.DNG")
    let second = DJICatalogue(
      photos: [a, b],
      recordCount: 2, handles: [a.handle, b.handle])
    XCTAssertFalse(try walk.accept(second))
    let boundary = DJICatalogue(
      photos: [b],
      recordCount: 1, handles: [b.handle])
    XCTAssertTrue(try walk.accept(boundary))
    XCTAssertEqual(walk.photos.count, 2)
  }

  func testFullDuplicatePageIsNotReportedAsACompleteCatalogue() throws {
    var walk = DJICatalogueWalk(storage: 1)
    let page = DJICatalogue(
      photos: [],
      recordCount: 45, handles: [0x4000_0010])
    XCTAssertFalse(try walk.accept(page))
    XCTAssertThrowsError(try walk.accept(page))
  }

  func testAnotherStoragesNumbersDoNotMoveTheWalk() throws {
    var walk = DJICatalogueWalk(storage: 1)
    let page = DJICatalogue(photos: [], recordCount: 2, handles: [0x0000_0003, 0x4000_0010])
    XCTAssertFalse(try walk.accept(page))
    XCTAssertEqual(walk.cursor, 0x4000_0010)
    let elsewhere = DJICatalogue(photos: [], recordCount: 1, handles: [0x0000_0002])
    XCTAssertThrowsError(try walk.accept(elsewhere))
  }

  func testTheAlbumAndEveryFileAreAskedForByOneByte() {
    let album = DJIMedia.listQuery(sequence: 7, cursor: 0x4000_0001)
    let every = DJIMedia.listQuery(sequence: 7, cursor: 0x4000_0001, mode: .everyFile)
    XCTAssertEqual(album[16], 0x0d)
    XCTAssertEqual(every[16], 0)
    XCTAssertEqual(album.indices.filter { album[$0] != every[$0] }, [16])
  }

  func testAShootThatFillsAPageWithOneNumberDoesNotEndTheWalk() throws {
    var walk = DJICatalogueWalk(storage: 1, mode: .everyFile)
    let full = DJICatalogue(photos: [], recordCount: 45, handles: [0x4000_0010])
    XCTAssertFalse(try walk.accept(full))
    XCTAssertEqual(walk.cursor, 0x4000_0010)
    XCTAssertFalse(try walk.accept(full))
    XCTAssertEqual(walk.cursor, 0x4000_000f)
  }
}
