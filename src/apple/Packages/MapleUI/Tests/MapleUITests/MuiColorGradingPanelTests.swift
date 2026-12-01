import SwiftUI
import XCTest

@testable import MapleUI

final class MuiColorGradingPanelTests: XCTestCase {
  func testAZoneWritesThroughItsBindings() {
    var hue = 10.0
    let zone = MuiColorGradingZone(
      id: "shadows", title: "Shadows", hue: Binding(get: { hue }, set: { hue = $0 }),
      saturation: .constant(0))
    zone.hue.wrappedValue = 200
    XCTAssertEqual(hue, 200)
  }
}
