import XCTest

@testable import MapleLibraryUI

final class BrowsePanesTests: XCTestCase {
  private func panes(info: Bool, sidebar: Bool, photos: CGFloat) -> BrowsePanes {
    BrowsePanes(showsInfo: info, showsSidebar: sidebar, photoWidth: photos)
  }

  func testOpeningInfoClosesTheSidebarWhenBothDoNotFit() {
    let before = panes(info: false, sidebar: true, photos: 274)
    XCTAssertEqual(
      panes(info: true, sidebar: true, photos: 274).paneToClose(after: before), .sidebar)
  }

  func testOpeningTheSidebarClosesInfoWhenBothDoNotFit() {
    let before = panes(info: true, sidebar: true, photos: 554)
    XCTAssertEqual(panes(info: true, sidebar: true, photos: 274).paneToClose(after: before), .info)
  }

  func testNothingClosesWithRoomForBothOrOnlyOneOpen() {
    let before = panes(info: false, sidebar: true, photos: 634)
    XCTAssertNil(panes(info: true, sidebar: true, photos: 634).paneToClose(after: before))
    XCTAssertNil(panes(info: true, sidebar: false, photos: 274).paneToClose(after: before))
    XCTAssertNil(panes(info: false, sidebar: true, photos: 274).paneToClose(after: before))
  }
}
