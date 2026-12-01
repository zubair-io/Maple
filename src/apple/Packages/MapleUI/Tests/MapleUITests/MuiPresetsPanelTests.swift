import XCTest

@testable import MapleUI

final class MuiPresetsPanelTests: XCTestCase {
  func testAnItemCarriesItsSummary() {
    let item = MuiPresetItem(id: "flat", name: "Flat", summary: "1 setting")
    XCTAssertEqual(item.summary, "1 setting")
  }
}
