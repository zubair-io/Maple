import XCTest

@testable import MapleUI
@testable import MapleUIOrganisms

final class MuiCropToolbarTests: XCTestCase {
  func testTheAngleReadsToOneDecimalInDegrees() {
    XCTAssertEqual(MuiCropToolbar.angleLabel(0), "0.0°")
    XCTAssertEqual(MuiCropToolbar.angleLabel(7.54), "7.5°")
    XCTAssertEqual(MuiCropToolbar.angleLabel(-45), "-45.0°")
  }
}
