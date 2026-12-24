import MapleCore
import XCTest

@testable import MapleLibraryUI

/// #6393: the Trash browser and the trash and drop result sheets keep their
/// minimum size on a Mac or iPad and take a phone's width as it is.
/// #6389: an app's own screen gets the floating browse header where the grid
/// would have it.
final class LibrarySheetAndHeaderRuleTests: XCTestCase {
  func testASheetKeepsItsMinimumAtRegularWidth() {
    let minimum = SheetMinimumSize.minimum(width: 460, height: 380, isCompact: false)
    XCTAssertEqual(minimum.width, 460)
    XCTAssertEqual(minimum.height, 380)
  }

  func testASheetHasNoMinimumAtCompactWidth() {
    let minimum = SheetMinimumSize.minimum(width: 460, height: 380, isCompact: true)
    XCTAssertNil(minimum.width, "a 402 pt phone would cut a 460 pt sheet off at both edges")
    XCTAssertNil(minimum.height)
  }

  func testTheFloatingHeaderShowsAtRegularWidthOutsideThePhoneLayout() {
    XCTAssertTrue(FloatingBrowseHeader.shows(isRegularWidth: true, layout: .tablet))
    XCTAssertTrue(FloatingBrowseHeader.shows(isRegularWidth: true, layout: .desktop))
  }

  func testTheFloatingHeaderStaysHiddenOnAPhone() {
    XCTAssertFalse(FloatingBrowseHeader.shows(isRegularWidth: false, layout: .tablet))
    XCTAssertFalse(FloatingBrowseHeader.shows(isRegularWidth: true, layout: .phone))
    XCTAssertFalse(FloatingBrowseHeader.shows(isRegularWidth: false, layout: .phone))
  }

  func testTheTrailingGroupIsLeftOutWhenTheHostGivesItNothing() {
    let bare = BrowseHeaderModel(
      title: "Map", displayMode: nil, onBack: nil, isSidebarVisible: false,
      onSearch: nil, onSettings: nil, onToggleSidebar: nil)
    XCTAssertFalse(bare.hasTrailingControls)
  }

  func testSettingsAloneKeepsTheTrailingGroup() {
    let model = BrowseHeaderModel(
      title: "Map", displayMode: nil, onBack: nil, isSidebarVisible: true,
      onSettings: {}, onToggleSidebar: {})
    XCTAssertTrue(model.hasTrailingControls)
  }

  func testTheFolderGridKeepsItsPathLineUnlessTheHostHasOne() {
    let standard = BrowseHeaderModel(
      title: "Trip", displayMode: nil, onBack: nil, isSidebarVisible: false,
      onSettings: nil, onToggleSidebar: nil)
    let hosted = BrowseHeaderModel(
      title: "Trip", displayMode: nil, onBack: nil, isSidebarVisible: false,
      onSettings: nil, onToggleSidebar: nil, showsPathLine: false)
    XCTAssertTrue(standard.showsPathLine)
    XCTAssertFalse(hosted.showsPathLine)
  }
}
