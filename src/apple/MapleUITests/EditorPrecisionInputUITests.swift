import XCTest

#if os(iOS) && targetEnvironment(simulator)
  import UIKit

  /// The white-balance pad and the tone-curve plot on iPhone and iPad
  /// (#5121): both are reachable in the canvas-first editor, a press-drag on
  /// either edits the photo, and each drag is one Undo step. The simulator
  /// sends fingertip touches, so this exercises the fingertip path of the
  /// plot's touch-type-aware drag; an Apple Pencil needs a device.
  final class EditorPrecisionInputUITests: XCTestCase {
    private var launchedApp: XCUIApplication?
    private var stagedDirectory: URL?
    private var phone: Bool { UIDevice.current.userInterfaceIdiom == .phone }

    override func setUpWithError() throws { continueAfterFailure = false }

    override func tearDownWithError() throws {
      if let app = launchedApp {
        let tree = XCTAttachment(string: app.debugDescription)
        tree.name = "Final editor accessibility tree"
        tree.lifetime = .keepAlways
        add(tree)
        app.terminate()
      }
      if let stagedDirectory { try FileManager.default.removeItem(at: stagedDirectory) }
    }

    func testWhiteBalancePadDragIsOneUndoStep() throws {
      let app = try launchEditor()
      app.openEditorGroup("color")
      let setup = app.buttons["editor-subtool-setup"]
      if setup.waitForExistence(timeout: phone ? 5 : 2) { setup.tap() }

      let pad = element(app, "editor-wb-pad")
      XCTAssertTrue(pad.waitForExistence(timeout: 10), "White-balance pad is not reachable")
      XCTAssertEqual(pad.label, "White balance pad")
      scrollIntoPanel(pad, of: app)
      let initial = try XCTUnwrap(pad.value as? String)

      let start = pad.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.5))
      let end = pad.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.25))
      start.press(forDuration: 0.1, thenDragTo: end)
      waitForChange(of: pad, from: initial)
      let edited = try XCTUnwrap(pad.value as? String)
      XCTAssertTrue(edited.hasPrefix("Temperature "), edited)
      attachScreenshot(app, "White-balance pad after drag")

      tapUndo(app)
      XCTAssertEqual(pad.value as? String, initial, "One drag must be one Undo step")
    }

    func testToneCurveFingertipAddsThenGrabsAPoint() throws {
      let app = try launchEditor()
      app.openEditorTool("toneCurve")
      let plot = element(app, "editor-tone-curve-plot")
      XCTAssertTrue(plot.waitForExistence(timeout: 10), "Tone-curve plot is not reachable")
      XCTAssertTrue(element(app, "editor-tone-curve-knot-1").waitForExistence(timeout: 5))
      XCTAssertFalse(element(app, "editor-tone-curve-knot-2").exists)

      // A press on empty plot adds a point and drags it.
      let middle = plot.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
      middle.press(
        forDuration: 0.1,
        thenDragTo: plot.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3)))
      XCTAssertTrue(
        element(app, "editor-tone-curve-knot-2").waitForExistence(timeout: 5),
        "A press-drag on the plot did not add a curve point")
      XCTAssertFalse(element(app, "editor-tone-curve-knot-3").exists)

      // A fingertip 14 pt from that point grabs it instead of adding a
      // fourth: its reach is half a 44 pt touch target.
      let point = element(app, "editor-tone-curve-knot-1")
      let before = try XCTUnwrap(point.value as? String)
      let near = point.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        .withOffset(CGVector(dx: 10, dy: 10))
      near.press(forDuration: 0.1, thenDragTo: near.withOffset(CGVector(dx: 0, dy: 30)))
      waitForChange(of: point, from: before)
      XCTAssertFalse(
        element(app, "editor-tone-curve-knot-3").exists,
        "A fingertip beside a point must grab it, not add another")
      attachScreenshot(app, "Tone curve after fingertip drags")

      // Two drags, two Undo steps: the move, then the insertion.
      tapUndo(app)
      XCTAssertEqual(point.value as? String, before)
      XCTAssertTrue(element(app, "editor-tone-curve-knot-2").exists)
      tapUndo(app)
      wait(
        element(app, "editor-tone-curve-knot-2"),
        predicate: NSPredicate(format: "exists == 0"))
    }

    func testSwipingUpASliderScrollsThePanelAndDraggingItMovesTheValue() throws {
      let app = try launchEditor()
      app.openEditorTool("colorGrade")
      let slider = element(app, "editor-color-grading-blending")
      XCTAssertTrue(slider.waitForExistence(timeout: 10))
      scrollIntoPanel(slider, of: app)
      let initial = try XCTUnwrap(slider.value as? String)

      let line = slider.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.75))
      let top = slider.frame.minY
      line.press(forDuration: 0.05, thenDragTo: line.withOffset(CGVector(dx: 0, dy: -60)))
      XCTAssertEqual(slider.value as? String, initial, "A swipe up the panel moved the slider")
      XCTAssertLessThan(slider.frame.minY, top - 20, "The panel did not scroll")

      line.press(forDuration: 0.05, thenDragTo: line.withOffset(CGVector(dx: -60, dy: 0)))
      waitForChange(of: slider, from: initial)
      let quick = try shift(of: slider, from: initial)

      let dragged = try XCTUnwrap(slider.value as? String)
      line.press(forDuration: 0.9, thenDragTo: line.withOffset(CGVector(dx: -60, dy: 0)))
      waitForChange(of: slider, from: dragged)
      XCTAssertLessThan(try shift(of: slider, from: dragged), quick / 2, "A hold must drag finely")
    }

    func testRulerIgnoresAShakyDoubleTap() throws {
      let app = try launchEditor()
      let ruler = try openRuler(app)
      let undo = app.buttons["editor-undo"]
      let middle = ruler.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
      let shaken = middle.withOffset(CGVector(dx: 2, dy: 1))

      middle.tap()
      sleep(1)
      middle.press(forDuration: 0.05, thenDragTo: shaken)
      middle.press(forDuration: 0.05, thenDragTo: shaken)
      sleep(1)
      XCTAssertEqual(try amount(of: ruler), 0, "A tap moved the value")
      XCTAssertFalse(undo.exists && undo.isEnabled, "A tap left an Undo step")
    }

    func testRulerMovesWithTheFingerFromTheStart() throws {
      let app = try launchEditor()
      let ruler = try openRuler(app)
      let steps = element(app, "uitest-steps")
      XCTAssertEqual(steps.value as? String, "0")
      slowDrag(from: ruler.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)), by: -30)
      let count = try XCTUnwrap(Int(try XCTUnwrap(steps.value as? String)))
      XCTAssertGreaterThan(count, 6, "The ruler held the drag back, then jumped to its end")
    }

    func testRulerFollowsAShortSlowDragAndResets() throws {
      let app = try launchEditor()
      let ruler = try openRuler(app)
      let middle = ruler.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
      let perPoint = 10 / (Double(ruler.frame.width) * 3)
      slowDrag(from: middle, by: -30)
      let dragged = try amount(of: ruler)
      XCTAssertGreaterThan(
        abs(dragged), 20 * perPoint, "The ruler ignored the start of a slow drag")
      XCTAssertLessThan(abs(dragged), 31 * perPoint, "The value ran ahead of the finger")

      slowDrag(from: middle, by: -10)
      let nudge = abs(try amount(of: ruler) - dragged)
      XCTAssertGreaterThan(nudge, 0)
      XCTAssertLessThan(nudge, 8 * perPoint, "The value leapt when the drag began")

      let beforeReset = try amount(of: ruler)
      middle.doubleTap()
      sleep(1)
      XCTAssertEqual(try amount(of: ruler), 0, "A double tap did not reset the value")
      tapUndo(app)
      sleep(1)
      XCTAssertEqual(try amount(of: ruler), beforeReset, "A reset must be one Undo step")
      tapUndo(app)
      sleep(1)
      XCTAssertEqual(try amount(of: ruler), dragged, "A drag must be one Undo step")
    }

    func testTwoQuickNudgesAddUpInsteadOfResetting() throws {
      let app = try launchEditor()
      let ruler = try openRuler(app)
      let middle = ruler.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
      let left = middle.withOffset(CGVector(dx: -20, dy: 0))
      for _ in 0..<2 {
        middle.press(forDuration: 0, thenDragTo: left, withVelocity: 400, thenHoldForDuration: 0)
      }
      sleep(1)
      let perPoint = 10 / (Double(ruler.frame.width) * 3)
      XCTAssertGreaterThan(abs(try amount(of: ruler)), 24 * perPoint)
    }

    func testHoldingTheRulerDragsFinely() throws {
      let app = try launchEditor()
      let ruler = try openRuler(app)
      let middle = ruler.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
      slowDrag(from: middle, by: -60)
      let quick = abs(try amount(of: ruler))
      XCTAssertGreaterThan(quick, 0)
      slowDrag(from: middle, by: -60, hold: 0.9)
      let fine = abs(try amount(of: ruler)) - quick
      XCTAssertGreaterThan(fine, 0)
      XCTAssertLessThan(fine, quick / 2, "A hold must drag finely")
    }

    func testLineSliderFollowsAShortSlowDragAndResets() throws {
      let app = try launchEditor()
      app.openEditorTool("colorGrade")
      let slider = element(app, "editor-color-grading-blending")
      XCTAssertTrue(slider.waitForExistence(timeout: 10))
      scrollIntoPanel(slider, of: app)
      let initial = try XCTUnwrap(slider.value as? String)
      let line = slider.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.75))
      slowDrag(from: line, by: -30)
      XCTAssertNotEqual(slider.value as? String, initial, "The slider ignored a slow drag")
      line.doubleTap()
      sleep(1)
      XCTAssertEqual(slider.value as? String, initial, "A double tap did not reset the value")
    }

    // MARK: - Helpers

    private func openRuler(_ app: XCUIApplication) throws -> XCUIElement {
      try XCTSkipUnless(phone, "Only a phone shows the tape ruler")
      app.openEditorGroup("light")
      let ruler = element(app, "editor-drag-bar")
      XCTAssertTrue(ruler.waitForExistence(timeout: 5))
      return ruler
    }

    private func slowDrag(
      from start: XCUICoordinate, by distance: CGFloat, hold: TimeInterval = 0.05
    ) {
      start.press(
        forDuration: hold, thenDragTo: start.withOffset(CGVector(dx: distance, dy: 0)),
        withVelocity: 60, thenHoldForDuration: 0.1)
      sleep(1)
    }

    private func amount(of ruler: XCUIElement) throws -> Double {
      let text = try XCTUnwrap(ruler.value as? String)
      let number = text.replacingOccurrences(of: " EV", with: "")
        .replacingOccurrences(of: "\u{2212}", with: "-")
      return try XCTUnwrap(Double(number), text)
    }

    private func launchEditor() throws -> XCUIApplication {
      let fixture = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout/rgb-gradient.png")
      let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-precision-\(UUID().uuidString)", isDirectory: true)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
      stagedDirectory = directory
      let staged = directory.appendingPathComponent(fixture.lastPathComponent)
      try FileManager.default.copyItem(at: fixture, to: staged)
      let app = XCUIApplication()
      launchedApp = app
      app.launchArguments += ["-ApplePersistenceIgnoreState", "YES"]
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = staged.lastPathComponent
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = directory.path
      app.launchEnvironment["MAPLE_GPU_LIVE"] = "0"
      app.launchEnvironment["MAPLE_UITEST_STEPS"] = "1"
      XCUIDevice.shared.orientation = .portrait
      app.launch()
      let canvas = app.descendants(matching: .any)
        .matching(NSPredicate(format: "label == 'Editor canvas'")).firstMatch
      wait(canvas, predicate: NSPredicate(format: "exists == 1 AND value == 'canvas-render-ready'"))
      return app
    }

    private func element(_ app: XCUIApplication, _ identifier: String) -> XCUIElement {
      app.descendants(matching: .any).matching(identifier: identifier).firstMatch
    }

    private func shift(of slider: XCUIElement, from old: String) throws -> Double {
      let new = try XCTUnwrap(Double(try XCTUnwrap(slider.value as? String)))
      return abs(new - (try XCTUnwrap(Double(old))))
    }

    /// Drags in the panel's margin. A touch still reaches a control some 25 pt
    /// away, so the drag starts 48 pt above the target.
    private func scrollIntoPanel(_ target: XCUIElement, of app: XCUIApplication) {
      let panel = element(app, "editor-adjustments-panel")
      for _ in 0..<4 where !panel.frame.contains(target.frame) {
        let start = panel.coordinate(withNormalizedOffset: .zero)
          .withOffset(
            CGVector(
              dx: target.frame.minX - panel.frame.minX - 8,
              dy: min(target.frame.minY - panel.frame.minY - 48, panel.frame.height * 0.8)))
        start.press(
          forDuration: 0.05, thenDragTo: start.withOffset(CGVector(dx: 0, dy: -120)),
          withVelocity: .slow, thenHoldForDuration: 0.2)
      }
      XCTAssertTrue(panel.frame.contains(target.frame), "\(target) stays outside the panel")
    }

    private func tapUndo(_ app: XCUIApplication) {
      let undo = app.buttons["editor-undo"]
      wait(
        undo,
        predicate: NSPredicate { object, _ in (object as? XCUIElement)?.isHittable == true })
      undo.tap()
    }

    private func waitForChange(of element: XCUIElement, from value: String) {
      wait(
        element,
        predicate: NSPredicate { object, _ in
          ((object as? XCUIElement)?.value as? String).map { $0 != value } ?? false
        })
    }

    private func attachScreenshot(_ app: XCUIApplication, _ name: String) {
      let shot = XCTAttachment(screenshot: app.screenshot())
      shot.name = "\(phone ? "iPhone" : "iPad") \(name)"
      shot.lifetime = .keepAlways
      add(shot)
    }

    private func wait(_ element: XCUIElement, predicate: NSPredicate) {
      let expectation = XCTNSPredicateExpectation(predicate: predicate, object: element)
      XCTAssertEqual(XCTWaiter.wait(for: [expectation], timeout: 30), .completed)
    }
  }
#endif
