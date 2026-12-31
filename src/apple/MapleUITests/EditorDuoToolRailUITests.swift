// Duo editor tool reachability: the rail and its More menu reach every tool,
// opened or closed, in either orientation.

import XCTest

#if os(iOS) && targetEnvironment(simulator)
  import UIKit

  final class EditorDuoToolRailUITests: XCTestCase {
    override func setUpWithError() throws { continueAfterFailure = false }

    override func tearDown() { XCUIDevice.shared.orientation = .portrait }

    func testEveryToolIsReachableInEachOrientation() throws {
      let (app, directory) = try launchEditor()
      defer {
        app.terminate()
        try? FileManager.default.removeItem(at: directory)
      }
      for orientation: UIDeviceOrientation in [.portrait, .landscapeLeft] {
        XCUIDevice.shared.orientation = orientation
        let window = app.windows.firstMatch.frame
        if window.width > window.height && window.height > 600 {
          let dock = app.editorElement("editor-tool-dock")
          XCTAssertTrue(dock.waitForExistence(timeout: 10))
          // The dock's frame starts inside the plate's 4 pt padding.
          XCTAssertEqual(
            window.maxX - dock.frame.maxX, 14 + 4, accuracy: 1, "The rail left the trailing edge")
        }
        for group in ["color", "effects", "detail", "light"] {
          let button = app.buttons["editor-dock-group-\(group)"]
          XCTAssertTrue(button.waitForExistence(timeout: 10), "Missing \(group)")
          XCTAssertTrue(button.isHittable, "\(group) is hidden or clipped")
          app.openEditorGroup(group)
          XCTAssertTrue(button.isSelected)
        }
        for (tool, panel) in [
          ("toneCurve", "editor-tone-curve-plot"), ("mask", "editor-mask-panel"),
          ("heal", "editor-retouch-panel"), ("presets", "editor-presets-panel"),
        ] {
          app.openEditorTool(tool)
          XCTAssertTrue(
            app.editorElement(panel).waitForExistence(timeout: 5), "\(tool) did not open")
        }
        app.openEditorTool("crop")
        XCTAssertTrue(app.buttons["editor-crop-done"].waitForExistence(timeout: 5))
        app.openEditorGroup("light")
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "Editor rail \(orientation.rawValue)"
        shot.lifetime = .keepAlways
        add(shot)
      }
    }

    func testTheOpenGroupHidesAndShowsThePanel() throws {
      let (app, directory) = try launchEditor()
      defer {
        app.terminate()
        try? FileManager.default.removeItem(at: directory)
      }
      let panel = app.editorElement("editor-adjustments-panel")
      XCTAssertTrue(panel.waitForExistence(timeout: 10))
      app.buttons["editor-dock-group-light"].tap()
      XCTAssertTrue(panel.waitForNonExistence(timeout: 5))
      app.buttons["editor-dock-group-light"].tap()
      XCTAssertTrue(panel.waitForExistence(timeout: 5))
    }

    private func launchEditor() throws -> (XCUIApplication, URL) {
      let fixture = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout/rgb-gradient.png")
      let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-duo-rail-\(UUID().uuidString)", isDirectory: true)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
      try FileManager.default.copyItem(
        at: fixture, to: directory.appendingPathComponent(fixture.lastPathComponent))
      let app = XCUIApplication()
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = fixture.lastPathComponent
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = directory.path
      app.launchEnvironment["MAPLE_GPU_LIVE"] = "0"
      app.launch()
      return (app, directory)
    }
  }
#endif
