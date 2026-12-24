import XCTest

#if os(iOS) && targetEnvironment(simulator)
  final class PhoneDuoSelectionUITests: XCTestCase {
    func testBrowseSelectionStaysInBrowseAndCanClear() throws {
      let fixture = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures")
        .appendingPathComponent("layout")
        .appendingPathComponent("rgb-gradient.png")
      let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-duo-selection-\(UUID().uuidString)", isDirectory: true)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
      defer { try? FileManager.default.removeItem(at: directory) }
      try FileManager.default.copyItem(
        at: fixture, to: directory.appendingPathComponent(fixture.lastPathComponent))

      let app = XCUIApplication()
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = fixture.lastPathComponent
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = directory.path
      app.launchEnvironment["MAPLE_UITEST_START"] = "browse"
      app.launch()
      defer { app.terminate() }

      let select = app.buttons["multi-select-toggle"]
      let tile = app.buttons["thumb-rgb-gradient"].firstMatch
      XCTAssertTrue(select.waitForExistence(timeout: 10))
      XCTAssertTrue(tile.waitForExistence(timeout: 10))
      select.tap()
      XCTAssertTrue(app.otherElements["selection-bar"].waitForExistence(timeout: 5))
      XCTAssertFalse(app.buttons["selection-export"].isEnabled)
      XCTAssertFalse(app.buttons["selection-rate"].isEnabled)
      XCTAssertTrue(tile.label.contains("not selected"))
      tile.tap()
      XCTAssertTrue(tile.label.contains("selected"))
      XCTAssertTrue(app.staticTexts["selection-count"].label.contains("1"))
      XCTAssertFalse(app.otherElements["preview-view"].exists)
      XCTAssertTrue(app.buttons["selection-export"].isEnabled)
      app.buttons["selection-export"].tap()
      XCTAssertTrue(app.navigationBars["Export Photos"].waitForExistence(timeout: 5))
      app.buttons["batch-export-cancel"].tap()
      XCTAssertTrue(app.buttons["selection-done"].waitForExistence(timeout: 5))

      let closedScreenshot = XCTAttachment(screenshot: app.screenshot())
      closedScreenshot.name = "Duo Browse selection closed"
      closedScreenshot.lifetime = .keepAlways
      add(closedScreenshot)

      app.buttons["browse-more-menu"].tap()
      app.buttons["browse-view-select-all"].tap()
      waitForLabel("not selected", of: tile)
      app.buttons["browse-more-menu"].tap()
      app.buttons["browse-view-select-all"].tap()
      waitForLabel(", selected", of: tile)

      app.buttons["selection-done"].tap()
      XCTAssertFalse(app.otherElements["selection-bar"].exists)
      XCTAssertTrue(tile.exists)
    }

    private func waitForLabel(_ text: String, of element: XCUIElement) {
      let matches = expectation(
        for: NSPredicate(format: "label CONTAINS %@", text), evaluatedWith: element)
      wait(for: [matches], timeout: 5)
    }
  }
#endif
