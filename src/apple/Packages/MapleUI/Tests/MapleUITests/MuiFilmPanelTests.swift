import XCTest

@testable import MapleUI

final class MuiFilmPanelTests: XCTestCase {
  func testALookIsIdentifiedByItsCatalogId() {
    let looks = [MuiFilmLook(id: "kodak", name: "Kodak Gold"), MuiFilmLook(id: "portra", name: "Portra 400")]
    XCTAssertEqual(looks.map(\.id), ["kodak", "portra"])
  }
}
