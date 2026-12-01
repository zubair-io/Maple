import XCTest

@testable import MapleUI
@testable import MapleUIMolecules

final class MuiFilmstripRowTests: XCTestCase {
  func testTheBandLeavesTwoPointsAboveAndBelowItsTiles() {
    XCTAssertEqual(MuiFilmstripRowMetrics.height - MuiFilmstripTileShape.row.size.height, 4)
  }
}
