// EditorCanvasSeedTests — #5731. The editor keeps its provisional seed on
// screen until the first developed frame replaces it.

import XCTest

@testable import MapleCore

final class EditorCanvasSeedTests: XCTestCase {
  func testSeedStaysUpUntilRealPixelsAreOnScreen() {
    XCTAssertTrue(EditorCanvasSeed.isVisible(showingOriginal: false, hasOnscreenFrame: false))
    XCTAssertFalse(EditorCanvasSeed.isVisible(showingOriginal: false, hasOnscreenFrame: true))
    XCTAssertFalse(EditorCanvasSeed.isVisible(showingOriginal: true, hasOnscreenFrame: false))
  }
}
