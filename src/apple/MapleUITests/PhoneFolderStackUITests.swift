// PhoneFolderStackUITests.swift — iPhone Library folder stack (#5674).
//
// Opening a subfolder pushes it onto the library's navigation stack. The
// back swipe walks up to the parent, interactively and cancellably, and
// opens the sources only at the source root. The path line at the foot
// opens any folder above, and its camera opens the sources from any depth
// (#6806).
//
//   xcodebuild test -project src/apple/Maple.xcodeproj -scheme Maple \
//     -destination 'platform=iOS Simulator,name=iPhone 17 Pro' \
//     -only-testing:MapleUITests/PhoneFolderStackUITests
//
// Needs no RAW fixtures: the tree is staged from the committed layout PNG.

import XCTest

#if os(iOS) && targetEnvironment(simulator)
  import UIKit

  final class PhoneFolderStackUITests: XCTestCase {
    private var root: URL!
    private var app: XCUIApplication!

    override func setUpWithError() throws {
      continueAfterFailure = false
      try XCTSkipUnless(
        UIDevice.current.userInterfaceIdiom == .phone,
        "The folder stack is the iPhone's; iPad and Mac load folders in place.")
      let image = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout/rgb-gradient.png")
      root = FileManager.default.temporaryDirectory
        .appendingPathComponent("Shoot \(UUID().uuidString.prefix(4))", isDirectory: true)
      let day = root.appendingPathComponent("Day 1", isDirectory: true)
      let picks = day.appendingPathComponent("Picks", isDirectory: true)
      try FileManager.default.createDirectory(at: picks, withIntermediateDirectories: true)
      try FileManager.default.copyItem(
        at: image, to: root.appendingPathComponent("rgb-gradient.png"))
      try FileManager.default.copyItem(at: image, to: picks.appendingPathComponent("pick.png"))
      for index in 0..<160 {
        try FileManager.default.copyItem(
          at: image, to: day.appendingPathComponent(String(format: "frame-%03d.png", index)))
      }
      app = XCUIApplication()
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = "rgb-gradient.png"
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = root.path
      app.launchArguments = ["--uitest-browse"]
      app.launch()
      XCTAssertTrue(
        app.buttons["thumb-rgb-gradient"].waitForExistence(timeout: 30),
        "The staged root folder never loaded.")
    }

    override func tearDownWithError() throws {
      app?.terminate()
      if let root { try? FileManager.default.removeItem(at: root) }
    }

    func testSwipeWalksUpTheFolderStackThenOpensTheSources() throws {
      let rootTitle = root.lastPathComponent
      openFolder("Day 1")
      assertTitle("Day 1", backTo: rootTitle)

      openFolder("Picks")
      assertTitle("Picks", backTo: "Day 1")
      XCTAssertTrue(app.buttons["thumb-pick"].waitForExistence(timeout: 10))

      swipeRight(from: 0.1, to: 0.3, slowly: true)
      assertTitle("Picks", backTo: "Day 1", "A short, slow swipe cancels and stays on the child.")

      swipeBack()
      assertTitle("Day 1", backTo: rootTitle)
      XCTAssertTrue(
        app.buttons["Folder Picks"].waitForExistence(timeout: 5),
        "The parent's listing is still there after the pop.")

      crumb(rootTitle).tap()
      waitForTitle(rootTitle)
      XCTAssertFalse(isSideMenuOpen, "Popping to the root must not open the menu.")

      swipeRight(from: 0, to: 0.85, slowly: false)
      XCTAssertTrue(waitForSideMenu(), "At the root the edge swipe opens the side menu.")
    }

    func testParentKeepsItsScrollPositionUnderTheChild() throws {
      openFolder("Day 1")
      let picks = app.buttons["Folder Picks"]
      XCTAssertTrue(picks.waitForExistence(timeout: 10))
      let unscrolledY = picks.frame.minY
      let grid = app.scrollViews["browse-scroll"].firstMatch
      // A short scroll that keeps the Picks tile below the head.
      let start = grid.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.7))
      start.press(
        forDuration: 0.05,
        thenDragTo: grid.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.62)),
        withVelocity: .slow, thenHoldForDuration: 0.3)
      let scrolledY = picks.frame.minY
      XCTAssertNotEqual(scrolledY, unscrolledY, accuracy: 2, "The parent grid never scrolled.")

      picks.tap()
      waitForTitle("Picks")
      XCTAssertTrue(app.buttons["thumb-pick"].waitForExistence(timeout: 10))
      swipeBack()
      waitForTitle("Day 1")

      XCTAssertEqual(
        app.buttons["Folder Picks"].frame.minY, scrolledY, accuracy: 2,
        "Back lands on the parent exactly where the user left it.")
    }

    func testPathLineOpensAnyFolderAboveAndTheSourcesAtAnyDepth() throws {
      let rootTitle = root.lastPathComponent
      openFolder("Day 1")
      openFolder("Picks")
      sources.tap()
      XCTAssertTrue(waitForSideMenu(), "The camera opens the sources while deep.")
      app.windows.firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.95, dy: 0.5)).tap()
      XCTAssertTrue(waitForSideMenuClosed())
      waitForTitle("Picks")

      if crumb(rootTitle).exists {
        crumb(rootTitle).tap()
      } else {
        app.buttons["browse-crumb-more"].tap()
        waitForTitle("Day 1")
        crumb(rootTitle).tap()
      }
      waitForTitle(rootTitle)
      sources.tap()
      XCTAssertTrue(waitForSideMenu(), "The camera opens the sources at the root.")
    }

    func testSettingsOpenFromMoreAndClose() throws {
      app.buttons["browse-more-menu"].tap()
      let settings = app.buttons["browse-view-settings"]
      XCTAssertTrue(settings.waitForExistence(timeout: 5))
      settings.tap()
      XCTAssertTrue(app.navigationBars["Settings"].waitForExistence(timeout: 5))
      app.buttons["settings-done"].tap()
      XCTAssertTrue(app.navigationBars["Settings"].waitForNonExistence(timeout: 5))
    }

    // MARK: - Helpers

    private var sources: XCUIElement { app.buttons["browse-sidebar-toggle"].firstMatch }

    private func crumb(_ name: String) -> XCUIElement {
      app.buttons["browse-crumb-\(name)"].firstMatch
    }

    /// The side menu stays in the hierarchy while closed, parked off screen.
    private var isSideMenuOpen: Bool {
      let row = app.buttons["All Photos"].firstMatch
      return row.exists && row.isHittable && row.frame.minX >= 0
    }

    private func openFolder(_ name: String) {
      let tile = app.buttons["Folder \(name)"]
      XCTAssertTrue(tile.waitForExistence(timeout: 10), "No tile for folder \(name).")
      tile.tap()
      waitForTitle(name)
    }

    private func waitForTitle(_ title: String, file: StaticString = #filePath, line: UInt = #line) {
      let found = app.staticTexts.matching(
        NSPredicate(format: "identifier == 'browse-title' AND label == %@", title)
      ).firstMatch.waitForExistence(timeout: 10)
      if !found {
        let tree = XCTAttachment(string: app.debugDescription)
        tree.name = "Hierarchy without \(title)"
        tree.lifetime = .keepAlways
        add(tree)
      }
      XCTAssertTrue(found, "Expected the \(title) screen on top.", file: file, line: line)
    }

    private func assertTitle(
      _ title: String, backTo parent: String, _ message: String = "",
      file: StaticString = #filePath, line: UInt = #line
    ) {
      waitForTitle(title, file: file, line: line)
      XCTAssertTrue(
        crumb(parent).exists || app.buttons["browse-crumb-more"].exists,
        "The path line leads back to \(parent). \(message)", file: file, line: line)
    }

    /// A short, slow left-to-right drag that a user abandons part way.
    private func swipeRight(from startFraction: CGFloat, to endFraction: CGFloat, slowly: Bool) {
      let origin = app.coordinate(withNormalizedOffset: .zero)
      let width = app.frame.width
      let midY = app.frame.height / 2
      let start = origin.withOffset(CGVector(dx: max(1, width * startFraction), dy: midY))
      let end = origin.withOffset(CGVector(dx: width * endFraction, dy: midY))
      start.press(
        forDuration: 0.01, thenDragTo: end,
        withVelocity: slowly ? .slow : XCUIGestureVelocity(1200),
        thenHoldForDuration: slowly ? 0.3 : 0)
    }

    /// A committed left-to-right swipe across the folder's grid. Below the
    /// root iOS pops from anywhere on the content, not only the edge.
    private func swipeBack() {
      app.scrollViews["browse-scroll"].firstMatch.swipeRight(velocity: .fast)
    }

    private func waitForSideMenu() -> Bool {
      let open = expectation(for: NSPredicate { _, _ in self.isSideMenuOpen }, evaluatedWith: nil)
      return XCTWaiter.wait(for: [open], timeout: 5) == .completed
    }

    private func waitForSideMenuClosed() -> Bool {
      let closed = expectation(
        for: NSPredicate { _, _ in !self.isSideMenuOpen }, evaluatedWith: nil)
      return XCTWaiter.wait(for: [closed], timeout: 5) == .completed
    }
  }
#endif
