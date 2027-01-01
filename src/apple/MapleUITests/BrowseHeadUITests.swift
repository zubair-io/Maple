import XCTest

#if os(iOS) && targetEnvironment(simulator)
  import UIKit

  /// iPad Browse opens with the folder's name and its controls on one line and
  /// ends with the path line (#6791), with no navigation-bar title band above
  /// the head (#5435).
  final class BrowseHeadUITests: XCTestCase {
    func testHeadAndPathLineOnIPad() throws {
      continueAfterFailure = false
      guard UIDevice.current.userInterfaceIdiom == .pad else {
        throw XCTSkip("The iPhone Library has its own tab-shell header.")
      }
      let fixture = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout/rgb-gradient.png")
      let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("Federal Way \(UUID().uuidString.prefix(4))", isDirectory: true)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
      defer { try? FileManager.default.removeItem(at: directory) }
      try FileManager.default.copyItem(
        at: fixture, to: directory.appendingPathComponent(fixture.lastPathComponent))
      let app = XCUIApplication()
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = fixture.lastPathComponent
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = directory.path
      // The app keeps its filter between launches; every launch here starts without one.
      app.launchArguments = ["--uitest-browse", "-browse.query", ""]
      defer {
        app.terminate()
        XCUIDevice.shared.orientation = .portrait
      }

      for orientation in [UIDeviceOrientation.portrait, .landscapeLeft] {
        XCUIDevice.shared.orientation = orientation
        app.launch()
        XCTAssertTrue(app.buttons["thumb-rgb-gradient"].waitForExistence(timeout: 30))
        let sidebar = app.buttons["browse-sidebar-toggle"]
        if app.windows.firstMatch.frame.width < 768 {
          try assertNarrowWindow(app, sidebar: sidebar, folder: directory.lastPathComponent)
          app.terminate()
          continue
        }
        try assertHead(app, folder: directory.lastPathComponent)
        for label in ["Open photo…", "Add folder…"] {
          let action = app.buttons[label].firstMatch
          XCTAssertTrue(action.isHittable, "\(label) is at the foot of the sidebar")
          XCTAssertLessThanOrEqual(
            action.frame.maxY, app.descendants(matching: .any)["browse-path-line"].firstMatch.frame.minY + 1)
        }

        sidebar.tap()
        try assertHead(app, folder: directory.lastPathComponent)
        sidebar.tap()
        assertGridTakesKeys(app)
        assertFilterKeepsItsKeys(app)
        app.terminate()
      }
    }

    /// A hardware keyboard flags and rates the photo you come back from (#6968).
    private func assertGridTakesKeys(_ app: XCUIApplication) {
      // A tap opens the photo; coming back leaves it selected.
      let photo = app.buttons["thumb-rgb-gradient"]
      photo.tap()
      let back = app.buttons["Back to photos"].firstMatch
      XCTAssertTrue(back.waitForExistence(timeout: 10))
      back.tap()
      XCTAssertTrue(photo.waitForExistence(timeout: 10))
      for (key, spoken) in [
        ("p", "rgb-gradient, picked"), ("1", "rgb-gradient, picked, 1 star"),
        ("u", "rgb-gradient, 1 star"), ("0", "rgb-gradient"),
      ] {
        app.typeKey(key, modifierFlags: [])
        let marked = expectation(
          // A saved flag or rating also reads as an edit.
          for: NSPredicate(format: "label IN %@", [spoken, "\(spoken), edited"]),
          evaluatedWith: photo)
        wait(for: [marked], timeout: 10)
      }
    }

    /// The filter keeps the letters and digits typed into it.
    private func assertFilterKeepsItsKeys(_ app: XCUIApplication) {
      let field = app.descendants(matching: .any)["browse-query-field"].firstMatch
        .textFields.firstMatch
      XCTAssertTrue(field.waitForExistence(timeout: 10))
      field.tap()
      field.typeText("px0")
      // The iPad capitalises the first letter.
      XCTAssertEqual((field.value as? String)?.lowercased(), "px0")
    }

    /// The photos have the whole width until the camera opens the folder list (#6941).
    private func assertNarrowWindow(
      _ app: XCUIApplication, sidebar: XCUIElement, folder: String
    ) throws {
      let addFolder = app.buttons["Add folder"].firstMatch
      XCTAssertFalse(addFolder.isHittable, "The folder list starts hidden")
      try assertHead(app, folder: folder)
      sidebar.tap()
      XCTAssertTrue(addFolder.waitForExistence(timeout: 10), "The camera opens the folder list")
      XCTAssertTrue(addFolder.isHittable)
      sidebar.tap()
      try assertHead(app, folder: folder)
    }

    private func assertHead(_ app: XCUIApplication, folder: String) throws {
      let title = app.staticTexts["browse-title"].firstMatch
      XCTAssertTrue(title.waitForExistence(timeout: 10))
      XCTAssertEqual(title.label, folder)
      let window = app.windows.firstMatch.frame
      XCTAssertLessThan(
        title.frame.minY - window.minY, 80, "No title band may sit above the head")
      for id in ["multi-select-toggle", "browse-more-menu"] {
        let control = app.buttons[id].firstMatch
        XCTAssertEqual(
          app.buttons.matching(identifier: id).count, 1, "\(id) appears once, in the head")
        XCTAssertFalse(control.label.isEmpty, "\(id) has an accessibility label")
        // Under 600 pt of room the head puts its controls below the title.
        if window.maxX - title.frame.minX < 564 {
          XCTAssertGreaterThan(
            control.frame.minY, title.frame.maxY - 1, "\(id) sits under the title")
        } else {
          XCTAssertTrue(
            (title.frame.minY...title.frame.maxY).contains(control.frame.midY),
            "\(id) sits on the title's line")
        }
      }
      let summary = app.staticTexts["browse-summary"].firstMatch
      XCTAssertEqual(summary.label.prefix(7), "1 photo")
      let more = app.buttons["browse-more-menu"].firstMatch.frame
      XCTAssertEqual(summary.frame.minY - more.maxY, 12, accuracy: 2, "The count has room above it")
      XCTAssertEqual(more.maxX - summary.frame.maxX, 12, accuracy: 2, "and ends under More's dots")
      let here = app.staticTexts["browse-crumb-here"].firstMatch
      XCTAssertTrue(here.exists)
      XCTAssertGreaterThan(here.frame.midY, window.maxY - 90, "The path line is at the foot")
      let line = app.descendants(matching: .any)["browse-path-line"].firstMatch.frame
      XCTAssertEqual(line.minX, window.minX, accuracy: 1, "The path line runs under the sidebar")
      XCTAssertEqual(line.maxX, window.maxX, accuracy: 1)
      let attachment = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
      attachment.name = "iPad Browse head and path line"
      attachment.lifetime = .keepAlways
      add(attachment)
    }
  }
#endif
