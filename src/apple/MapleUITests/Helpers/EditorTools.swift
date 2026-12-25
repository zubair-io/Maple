import XCTest

/// Opens the editor's tools the way a person does: a rail entry, a sub-tool
/// inside its group, or an entry of the rail's More menu.
extension XCUIApplication {
  private static let subtoolGroups = [
    "hsl": "color", "bwMix": "color", "colorGrade": "effects",
    "lensCorrections": "detail", "defringe": "detail",
  ]
  private static let moreTools: Set = [
    "toneCurve", "filmLook", "geometry", "mask", "heal", "presets",
  ]

  /// Pressing the open group again would hide its panel, so an open one stays.
  func openEditorGroup(_ group: String) {
    let button = buttons["editor-dock-group-\(group)"]
    XCTAssertTrue(button.waitForExistence(timeout: 10), "Missing rail group: \(group)")
    if !button.isSelected { button.press() }
  }

  func openEditorTool(_ tool: String) {
    if Self.moreTools.contains(tool) {
      editorElement("editor-dock-more").press()
      let item = editorElement("editor-dock-tool-\(tool)")
      XCTAssertTrue(item.waitForExistence(timeout: 5), "More is missing \(tool)")
      item.press()
    } else if let group = Self.subtoolGroups[tool] {
      openEditorGroup(group)
      let button = buttons["editor-subtool-\(tool)"]
      XCTAssertTrue(button.waitForExistence(timeout: 5), "\(group) is missing \(tool)")
      button.press()
    } else {
      buttons["editor-dock-tool-\(tool)"].press()
    }
  }

  func editorElement(_ identifier: String) -> XCUIElement {
    descendants(matching: .any).matching(identifier: identifier).firstMatch
  }
}

extension XCUIElement {
  func press() {
    #if os(macOS)
      click()
    #else
      tap()
    #endif
  }
}
