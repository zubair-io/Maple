import SwiftUI
import XCTest

@testable import Maple

/// #6941: a window under 768 points gives the photos its whole width.
final class NarrowPaneTests: XCTestCase {
  func testNarrowingHidesTheSidebarAndWideningPutsItBack() {
    var pane = NarrowPane()
    XCTAssertEqual(pane.resize(toNarrow: true, showing: .all), .detailOnly)
    XCTAssertEqual(pane.resize(toNarrow: false, showing: .all), .all)
  }

  func testTheShellWaitsForTheFirstWidth() {
    var pane = NarrowPane()
    XCTAssertFalse(pane.isMeasured)
    _ = pane.resize(toNarrow: false, showing: .all)
    XCTAssertTrue(pane.isMeasured)
  }

  func testTheSystemCannotOpenTheSidebarInANarrowWindow() {
    var pane = NarrowPane()
    XCTAssertEqual(pane.answer(toSystem: .all, showing: .detailOnly), .all)
    _ = pane.resize(toNarrow: true, showing: .all)
    XCTAssertEqual(pane.answer(toSystem: .all, showing: .detailOnly), .detailOnly)
    XCTAssertEqual(pane.answer(toSystem: .detailOnly, showing: .all), .detailOnly)
  }

  func testWideningKeepsASidebarThatWasHiddenBefore() {
    var pane = NarrowPane()
    _ = pane.resize(toNarrow: true, showing: .detailOnly)
    XCTAssertEqual(pane.resize(toNarrow: false, showing: .all), .detailOnly)
  }

  func testASidebarOpenedInANarrowWindowStaysOpenWhileItResizes() {
    var pane = NarrowPane()
    _ = pane.resize(toNarrow: true, showing: .all)
    XCTAssertEqual(pane.resize(toNarrow: true, showing: .all), .all)
  }

  func testClosingAPhotoShowsTheSidebarOnlyInAWideWindow() {
    var pane = NarrowPane()
    XCTAssertEqual(pane.visibilityWhileBrowsing, .all)
    _ = pane.resize(toNarrow: true, showing: .all)
    XCTAssertEqual(pane.visibilityWhileBrowsing, .detailOnly)
  }

  func testACompactWindowStartsOnThePhotos() {
    XCTAssertEqual(NarrowPane().compactColumn, .detail)
  }
}
