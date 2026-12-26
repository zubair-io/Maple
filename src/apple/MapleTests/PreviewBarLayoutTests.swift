import XCTest

@testable import MapleLibraryUI

/// The zoom badge sits above the viewer bar's controls (#6851).
final class PreviewBarLayoutTests: XCTestCase {
  func testBadgeSitsOnTheBarsControlsNotItsFade() {
    let bar = PreviewBarLayout(width: 1210, height: 834)
    XCTAssertEqual(bar.badgeLift(barHeight: 168, canvasBelowBar: 0), 168 - bar.padding.top)
  }

  func testBadgeClearsTheSafeAreaUnderAFullBleedPhoto() {
    let bar = PreviewBarLayout(width: 890, height: 626)
    XCTAssertEqual(bar.badgeLift(barHeight: 210, canvasBelowBar: 20), 210 - bar.padding.top + 20)
  }

  func testBadgeCountsTheBandUnderACompactPhoto() {
    let bar = PreviewBarLayout(width: 402, height: 874)
    XCTAssertEqual(bar.badgeLift(barHeight: 240, canvasBelowBar: -70), 240 - bar.padding.top - 70)
  }

  func testBadgeStaysInItsCornerBeforeTheBarIsMeasured() {
    let bar = PreviewBarLayout(width: 402, height: 874)
    XCTAssertEqual(bar.badgeLift(barHeight: 0, canvasBelowBar: -70), 0)
  }
}
