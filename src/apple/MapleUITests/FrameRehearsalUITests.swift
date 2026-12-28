import QuartzCore
import XCTest

#if os(iOS)
  final class FrameRehearsalUITests: XCTestCase {
    private func mark(_ name: String, _ work: () -> Void) {
      let start = CACurrentMediaTime()
      work()
      print("FRAMEMARK \(name) \(start) \(CACurrentMediaTime())")
    }
    private func shot(_ name: String) {
      let a = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
      a.name = name; a.lifetime = .keepAlways; add(a)
    }

    /// Both settings in one test, so the phone asks for the passcode once.
    func testPreviewAndEditor() throws {
      continueAfterFailure = false
      for grid in ["YES", "NO", "YES", "NO"].prefix(Int(ProcessInfo.processInfo.environment["FR_ROUNDS"] ?? "4") ?? 4).enumerated() {
        try walk(grid: grid.element, name: "frames-\(grid.offset)-\(grid.element)")
      }
    }

    private func walk(grid: String, name run: String) throws {
      print("FRAMERUN \(run)")
      let env = ProcessInfo.processInfo.environment
      let app = XCUIApplication()
      app.launchEnvironment["MAPLE_FRAME_LOG_SEED"] = env["FR_SEED"] ?? "Documents/rawsmall"
      app.launchEnvironment["MAPLE_FRAME_LOG_COUNT"] = env["FR_COUNT"] ?? "12"
      app.launchArguments += ["-rustGridExperimental", grid]
      app.launchEnvironment["MAPLE_FRAME_LOG_NAME"] = run + ".json"
      app.launch()
      // Wait for the phone to be upright, as every other round is.
      let upright = Date(timeIntervalSinceNow: 60)
      while app.windows.firstMatch.frame.width > app.windows.firstMatch.frame.height, Date() < upright { sleep(1) }
      sleep(8)
      shot("grid")
      let window = app.windows.firstMatch
      func at(_ x: Double, _ y: Double) -> XCUICoordinate {
        window.coordinate(withNormalizedOffset: CGVector(dx: x, dy: y))
      }
      let preview = app.otherElements["preview-view"]
      // The standard grid has a button for each photo; tapping by place there
      // could fold a day instead.
      let photo = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'thumb-'")).firstMatch
      if photo.exists { photo.tap(); _ = preview.waitForExistence(timeout: 4) }
      for y in [0.35, 0.45, 0.55] where !preview.exists {
        at(0.2, y).tap()
        _ = preview.waitForExistence(timeout: 4)
      }
      XCTAssertTrue(preview.exists)
      sleep(4)
      shot("preview")
      mark("idle") { sleep(3) }
      let left = at(0.1, 0.45), right = at(0.7, 0.45), mid = at(0.55, 0.45), near = at(0.3, 0.38)
      mark("swipe between photos") {
        for _ in 0..<5 { right.press(forDuration: 0.01, thenDragTo: left, withVelocity: .fast, thenHoldForDuration: 0); usleep(700_000) }
      }
      shot("after swipes")
      mark("zoom past the still") { preview.pinch(withScale: 6, velocity: 4); sleep(3) }
      shot("preview zoomed")
      mark("pan zoomed preview") { for _ in 0..<3 { mid.press(forDuration: 0.01, thenDragTo: near); near.press(forDuration: 0.01, thenDragTo: mid) } }
      let edit = app.buttons["preview-edit"].firstMatch
      XCTAssertTrue(edit.exists)
      let canvas = app.descendants(matching: .any).matching(NSPredicate(format: "label == 'Editor canvas'")).firstMatch
      mark("open the editor") { edit.tap(); sleep(3) }
      XCTAssertTrue(canvas.waitForExistence(timeout: 20))
      sleep(4)
      shot("editor")
      mark("zoom the editor") { canvas.pinch(withScale: 5, velocity: 4); sleep(1) }
      mark("pan the editor") { for _ in 0..<3 { mid.press(forDuration: 0.01, thenDragTo: near); near.press(forDuration: 0.01, thenDragTo: mid) } }
      shot("editor zoomed")
      let slider = app.descendants(matching: .any).matching(identifier: "editor-drag-bar").firstMatch
      XCTAssertTrue(slider.waitForExistence(timeout: 8))
      let a = slider.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
      let b = slider.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.5))
      let c = slider.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.5))
      mark("drag a slider") {
        a.press(forDuration: 0.05, thenDragTo: b, withVelocity: 200, thenHoldForDuration: 0.1)
        b.press(forDuration: 0.05, thenDragTo: c, withVelocity: 200, thenHoldForDuration: 0.1)
      }
      shot("after slider")
      // The log saves itself every five seconds.
      sleep(6)
      XCTAssertEqual(app.state, .runningForeground)
    }
  }
#endif
