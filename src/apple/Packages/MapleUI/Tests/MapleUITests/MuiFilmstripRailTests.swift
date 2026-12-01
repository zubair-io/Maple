import XCTest

@testable import MapleUI
@testable import MapleUIMolecules

final class MuiFilmstripRailTests: XCTestCase {
  func testThumbnailsAreThreeByTwoInsideTheRailsPadding() {
    XCTAssertEqual(MuiFilmstripRailMetrics.thumbSize, CGSize(width: 94, height: 63))
  }

  func testTheRailTileIsLargerAndSquarerCorneredThanTheRowTile() {
    let rail = MuiFilmstripTileShape.rail(size: MuiFilmstripRailMetrics.thumbSize, fill: .black)
    XCTAssertEqual(rail.cornerRadius, 5)
    XCTAssertEqual(rail.strokeWidth, 2)
    XCTAssertFalse(rail.fadesIn)
    XCTAssertEqual(MuiFilmstripTileShape.row.size, CGSize(width: 44, height: 44))
    XCTAssertTrue(MuiFilmstripTileShape.row.fadesIn)
  }
}
