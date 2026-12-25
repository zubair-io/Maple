import XCTest

#if os(iOS) && targetEnvironment(simulator)
  import UIKit

  /// Uses the same committed image and DEBUG launch hook as the desktop
  /// layout harness. The simulator can stage that host fixture in a fresh
  /// temporary directory; device deployment is validated separately.
  final class EditorPhoneLayoutUITests: XCTestCase {
    private var launchedApp: XCUIApplication?
    private var stagedDirectory: URL?

    override func setUpWithError() throws { continueAfterFailure = false }

    override func tearDownWithError() throws {
      if let app = launchedApp {
        let tree = XCTAttachment(string: app.debugDescription)
        tree.name = "Final editor accessibility tree"
        tree.lifetime = .keepAlways
        add(tree)
        app.terminate()
      }
      XCUIDevice.shared.orientation = .portrait
      if let stagedDirectory { try FileManager.default.removeItem(at: stagedDirectory) }
    }

    func testDeviceControlFamilyAndSelectedToolSurviveRotation() throws {
      let fixture = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout/rgb-gradient.png")
      let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-phone-layout-\(UUID().uuidString)", isDirectory: true)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
      stagedDirectory = directory
      let staged = directory.appendingPathComponent(fixture.lastPathComponent)
      try FileManager.default.copyItem(at: fixture, to: staged)
      let original = try Data(contentsOf: staged)
      let app = XCUIApplication()
      launchedApp = app
      app.launchArguments += ["-ApplePersistenceIgnoreState", "YES"]
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = staged.lastPathComponent
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = directory.path
      app.launchEnvironment["MAPLE_GPU_LIVE"] = "0"
      XCUIDevice.shared.orientation = .portrait
      app.launch()
      let canvas = app.descendants(matching: .any)
        .matching(NSPredicate(format: "label == 'Editor canvas'")).firstMatch
      wait(canvas, predicate: NSPredicate(format: "exists == 1 AND value == 'canvas-render-ready'"))

      let phone = UIDevice.current.userInterfaceIdiom == .phone
      app.openEditorTool("bwMix")
      let blackWhite = element(app, "editor-bw-toggle")
      XCTAssertTrue(blackWhite.waitForExistence(timeout: 5))
      let initial = try XCTUnwrap(blackWhite.value as? String)
      blackWhite.tap()
      wait(
        blackWhite,
        predicate: NSPredicate { object, _ in
          (object as? XCUIElement)?.value as? String != initial
        })
      let edited = try XCTUnwrap(blackWhite.value as? String)
      XCTAssertNotEqual(edited, initial)

      for orientation: UIDeviceOrientation in [.landscapeLeft, .portrait, .landscapeRight] {
        XCUIDevice.shared.orientation = orientation
        let landscape = orientation != .portrait
        wait(
          app.windows.firstMatch,
          predicate: NSPredicate { _, _ in
            let frame = app.windows.firstMatch.frame
            return landscape ? frame.width > frame.height : frame.height > frame.width
          })
        let panel = element(app, "editor-adjustments-panel")
        let dock = element(app, "editor-tool-dock")
        XCTAssertTrue(panel.exists)
        XCTAssertTrue(dock.exists)
        XCTAssertTrue(app.buttons["editor-subtool-bwMix"].isSelected)
        XCTAssertTrue(app.buttons["editor-dock-group-color"].isSelected)
        if !phone && landscape {
          XCTAssertGreaterThan(dock.frame.height, dock.frame.width)
          XCTAssertLessThanOrEqual(panel.frame.maxX, dock.frame.minX)
        } else {
          XCTAssertGreaterThan(dock.frame.width, dock.frame.height)
          XCTAssertLessThanOrEqual(panel.frame.maxY, dock.frame.minY)
        }
        for id in [
          "editor-hsl-section", "editor-tone-curve-section",
          "editor-color-grading-panel", "editor-mask-panel", "editor-retouch-panel",
          "editor-drag-bar",
        ] {
          XCTAssertFalse(element(app, id).exists, "Unselected panel: \(id)")
        }
        XCTAssertEqual(blackWhite.value as? String, edited)
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "\(phone ? "iPhone compact" : "iPad") \(orientation.rawValue)"
        shot.lifetime = .keepAlways
        add(shot)
      }
      let undo = app.buttons["editor-undo"]
      wait(
        undo,
        predicate: NSPredicate { object, _ in
          (object as? XCUIElement)?.isHittable == true
        })
      undo.tap()
      XCTAssertEqual(blackWhite.value as? String, initial)

      // Switching tools replaces the one active surface, and every group
      // stays reachable even under a tall panel.
      app.openEditorTool("hsl")
      XCTAssertTrue(element(app, "editor-hsl-section").waitForExistence(timeout: 5))
      XCTAssertFalse(blackWhite.exists)
      for tool in ["toneCurve", "filmLook", "colorGrade", "lensCorrections", "heal", "mask"] {
        app.openEditorTool(tool)
        let panel = element(app, "editor-adjustments-panel")
        XCTAssertTrue(panel.exists)
        XCTAssertLessThanOrEqual(panel.frame.height, app.windows.firstMatch.frame.height * 0.9)
        for id in ["light", "color", "effects", "detail"] {
          XCTAssertTrue(app.buttons["editor-dock-group-\(id)"].isHittable)
        }
        XCTAssertFalse(element(app, "editor-hsl-section").exists)
      }
      wait(
        element(app, "editor-mask-add-menu"),
        predicate: NSPredicate { object, _ in
          (object as? XCUIElement)?.isHittable == true
        })
      XCTAssertFalse(element(app, "editor-drag-bar").exists)
      XCTAssertEqual(try Data(contentsOf: staged), original)
    }

    func testVectorscopeDoesNotCoverGradingControlsInEitherOrientation() throws {
      let fixture = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout/rgb-gradient.png")
      let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-phone-scope-\(UUID().uuidString)", isDirectory: true)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
      stagedDirectory = directory
      let staged = directory.appendingPathComponent(fixture.lastPathComponent)
      try FileManager.default.copyItem(at: fixture, to: staged)
      let original = try Data(contentsOf: staged)
      let app = XCUIApplication()
      launchedApp = app
      app.launchArguments = ["-editor.showsScope", "YES"]
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = staged.lastPathComponent
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = directory.path
      app.launchEnvironment["MAPLE_GPU_LIVE"] = "0"
      XCUIDevice.shared.orientation = .portrait
      app.launch()
      app.openEditorTool("colorGrade")
      for orientation: UIDeviceOrientation in [.portrait, .landscapeLeft, .landscapeRight] {
        XCUIDevice.shared.orientation = orientation
        wait(
          app.windows.firstMatch,
          predicate: NSPredicate { _, _ in
            let frame = app.windows.firstMatch.frame
            return orientation == .portrait
              ? frame.height > frame.width : frame.width > frame.height
          })
        let selected = element(app, "editor-adjustments-panel")
        let scope = element(app, "editor-vectorscope-hud")
        let blending = element(app, "editor-color-grading-blending")
        XCTAssertTrue(scope.waitForExistence(timeout: 5))
        for id in ["editor-adjustments-panel", "editor-tool-dock", "editor-undo", "editor-back"] {
          XCTAssertFalse(scope.frame.intersects(element(app, id).frame), "Scope overlaps \(id)")
        }
        for id in ["light", "color", "effects", "detail"] {
          XCTAssertTrue(app.buttons["editor-dock-group-\(id)"].isHittable)
        }
        revealControl(blending, in: selected, leadingContent: blending)
        XCTAssertTrue(blending.exists)
        XCTAssertTrue(blending.isHittable, "Grading must remain reachable with scope enabled")
        XCTAssertFalse(scope.frame.intersects(blending.frame))
        let shadow = element(app, "color-grade-shadow-edge-handle")
        let highlight = element(app, "color-grade-highlight-edge-handle")
        XCTAssertTrue(shadow.exists && highlight.exists)
        revealControl(shadow, in: selected, leadingContent: blending)
        XCTAssertTrue(shadow.isHittable && highlight.isHittable)
        XCTAssertFalse(
          shadow.frame.intersects(highlight.frame), "Coincident pivots need distinct touch targets")
        let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        shot.name = "iPhone grading with scope \(orientation.rawValue)"
        shot.lifetime = .keepAlways
        add(shot)
      }
      XCTAssertEqual(try Data(contentsOf: staged), original)
    }

    func testCompactResetAllRestoresAdjustment() throws {
      let fixture = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout/rgb-gradient.png")
      let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-phone-reset-\(UUID().uuidString)", isDirectory: true)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
      defer { try? FileManager.default.removeItem(at: directory) }
      let staged = directory.appendingPathComponent(fixture.lastPathComponent)
      try FileManager.default.copyItem(at: fixture, to: staged)
      let original = try Data(contentsOf: staged)

      XCUIDevice.shared.orientation = .portrait
      let app = XCUIApplication()
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = staged.lastPathComponent
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = directory.path
      app.launchEnvironment["MAPLE_GPU_LIVE"] = "0"
      app.launch()
      defer { app.terminate() }
      app.openEditorTool("bwMix")
      let blackWhite = element(app, "editor-bw-toggle")
      let initial = try XCTUnwrap(blackWhite.value as? String)
      blackWhite.tap()
      wait(blackWhite, predicate: NSPredicate(format: "value != %@", initial))

      app.buttons["editor-more"].tap()
      let resetAll = element(app, "editor-reset-all")
      XCTAssertTrue(resetAll.waitForExistence(timeout: 5))
      resetAll.tap()
      wait(blackWhite, predicate: NSPredicate(format: "value == %@", initial))
      XCTAssertEqual(try Data(contentsOf: staged), original)
    }

    private func revealControl(
      _ target: XCUIElement, in selected: XCUIElement, leadingContent: XCUIElement
    ) {
      // Use the leading padding instead of beginning on a horizontal slider.
      for _ in 0..<10 where !selected.frame.contains(target.frame) {
        let height = selected.frame.height
        let shift = min(max(selected.frame.midY - target.frame.midY, -height * 0.6), height * 0.6)
        let x = max(1, leadingContent.frame.minX - selected.frame.minX - 8)
        let origin = selected.coordinate(withNormalizedOffset: .zero)
        let start = origin.withOffset(CGVector(dx: x, dy: height / 2 - shift / 2))
        let end = origin.withOffset(CGVector(dx: x, dy: height / 2 + shift / 2))
        start.press(
          forDuration: 0.05, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.2)
      }
    }

    private func element(_ app: XCUIApplication, _ id: String) -> XCUIElement {
      app.descendants(matching: .any).matching(identifier: id).firstMatch
    }

    private func wait(_ element: XCUIElement, predicate: NSPredicate) {
      XCTAssertEqual(
        XCTWaiter.wait(
          for: [
            XCTNSPredicateExpectation(predicate: predicate, object: element)
          ], timeout: 30), .completed)
    }
  }
#endif
