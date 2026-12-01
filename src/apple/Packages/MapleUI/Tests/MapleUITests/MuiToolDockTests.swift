import XCTest

@testable import MapleUI

final class MuiToolDockTests: XCTestCase {
  func testAnItemIsUnmodifiedUnlessItsHostSaysSo() {
    let item = MuiToolDockItem(id: "crop", label: "Crop", isSelected: true, identifier: "dock-crop")
    XCTAssertFalse(item.isModified)
    XCTAssertTrue(item.isSelected)
  }
}
