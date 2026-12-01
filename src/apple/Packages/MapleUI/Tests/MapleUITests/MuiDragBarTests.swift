import XCTest

@testable import MapleUI
@testable import MapleUIMolecules

final class MuiDragBarTests: XCTestCase {
  func testTheRulerIsTheSliderInItsRulerStyle() {
    XCTAssertEqual(MuiDragBar(label: "Straighten", value: .constant(0)).style, .dragBar)
    XCTAssertEqual(
      MuiDragBar(label: "Straighten", value: .constant(0), axis: .vertical).style,
      .verticalDragBar)
  }
}
