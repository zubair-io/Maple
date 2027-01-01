import MapleCore
import SwiftUI
import UniformTypeIdentifiers
import XCTest

@testable import MapleLibrary
@testable import MapleLibraryUI

/// #6393: the Trash browser and the trash and drop result sheets keep their
/// minimum size on a Mac or iPad and take a phone's width as it is.
/// #6389: an app's own screen gets the floating browse header where the grid
/// would have it.
final class LibrarySheetAndHeaderRuleTests: XCTestCase {
  func testOpenPhotoOffersCameraFilesAndPictures() {
    for name in ["dng", "cr3", "nef", "arw", "x3f", "jpg", "heic", "png"] {
      let type = UTType(filenameExtension: name)
      XCTAssertTrue(SourceActions.photoTypes.contains { type == $0 }, name)
    }
    XCTAssertFalse(SourceActions.photoTypes.contains(.folder))
    XCTAssertFalse(SourceActions.photoTypes.contains(.movie))
  }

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

  /// #6941: a split view with room for one column keeps its navigation bar
  /// unless the host's sidebar button works there.
  func testTheHeadReplacesTheBarInACompactColumnOnlyWhenTheHostSaysSo() {
    func model(style: BrowseHeaderModel.Style = .pane, showsInCompact: Bool) -> BrowseHeaderModel {
      BrowseHeaderModel(
        title: "Trip", style: style, displayMode: nil, onBack: nil, isSidebarVisible: false,
        onSettings: nil, onToggleSidebar: nil, showsInCompact: showsInCompact)
    }
    XCTAssertTrue(model(showsInCompact: false).replacesNavigationBar(isCompact: false))
    XCTAssertFalse(model(showsInCompact: false).replacesNavigationBar(isCompact: true))
    XCTAssertTrue(model(showsInCompact: true).replacesNavigationBar(isCompact: true))
    XCTAssertTrue(
      model(style: .phone, showsInCompact: false).replacesNavigationBar(isCompact: true))
  }

  /// #6910: a host that names the folder itself gets one short row of tools.
  @MainActor func testAHostCanLeaveTheNameOutOfTheHead() throws {
    let long = "Autumn trip to the northern lakes and the old lighthouse 2026"
    for width in [711.0, 520] {
      let named = try head(long, showsTitle: true, width: width)
      let bare = try head(long, showsTitle: false, width: width)
      XCTAssertGreaterThan(named.height, 100)
      XCTAssertLessThanOrEqual(bare.height, 68, "a tool's 44 points and the space around it")
      XCTAssertEqual(
        bare.dataProvider?.data,
        try head("Lisbon", showsTitle: false, width: width).dataProvider?.data,
        "nothing drawn depends on the name")
      XCTAssertGreaterThan(bare.height, 44, "the tools are still there")
    }
  }

  @MainActor private func head(_ title: String, showsTitle: Bool, width: CGFloat) throws
    -> CGImage
  {
    let vm = BrowseViewModel()
    vm.assets = [AssetRef(url: URL(fileURLWithPath: "/nowhere/beach.dng"))]
    let model = BrowseHeaderModel(
      title: title, displayMode: nil, onBack: nil, isSidebarVisible: false,
      onSettings: nil, onToggleSidebar: nil, showsTitle: showsTitle)
    let head = BrowseHead(
      model: model, vm: vm, sessions: [:], shown: vm.assets, width: width, readMetadata: nil,
      reload: { _ in }, isInspecting: nil)
    return try XCTUnwrap(ImageRenderer(content: head.frame(width: width)).cgImage)
  }
}
