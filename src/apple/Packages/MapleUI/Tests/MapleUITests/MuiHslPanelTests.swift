import SwiftUI
import XCTest

@testable import MapleUI

final class MuiHslPanelTests: XCTestCase {
  func testABandCarriesItsSwatchAndModifiedMark() {
    let band = MuiHslPanelBand(id: "red", label: "Red", swatch: .red, isModified: true)
    XCTAssertEqual(band.id, "red")
    XCTAssertTrue(band.isModified)
  }
}
