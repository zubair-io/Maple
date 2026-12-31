import XCTest

/// Browse starts selecting from the head on a wide window, and from the filter
/// menu on a phone (#6904).
extension XCUIApplication {
  /// The button that leads to Select: Select itself, or the filter menu's.
  var selectEntry: XCUIElement {
    buttons.matching(
      NSPredicate(format: "identifier IN %@", ["multi-select-toggle", "grid-filter-button"])
    ).firstMatch
  }

  /// The menu with the actions on the selection.
  var selectionMenu: XCUIElement {
    let head = buttons["browse-more-menu"]
    return head.exists ? head : buttons["selection-more"]
  }

  func enterSelectMode(
    timeout: TimeInterval = 10, file: StaticString = #filePath, line: UInt = #line
  ) {
    XCTAssertTrue(
      selectEntry.waitForExistence(timeout: timeout), "Browse has no way to select",
      file: file, line: line)
    let filter = buttons["grid-filter-button"]
    if filter.exists { press(filter) }
    let select = buttons["multi-select-toggle"]
    XCTAssertTrue(
      select.waitForExistence(timeout: 10), "The menu has no Select", file: file, line: line)
    press(select)
  }

  private func press(_ element: XCUIElement) {
    #if os(macOS)
      element.click()
    #else
      element.tap()
    #endif
  }
}
