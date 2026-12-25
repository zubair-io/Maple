import XCTest

#if os(iOS) && targetEnvironment(simulator)
  import UIKit

  /// The iPad editor has the whole window: the folder list never sits beside
  /// it, and is back once the photo is closed (#6832).
  final class EditorFullWidthUITests: XCTestCase {
    func testTheEditorFillsTheWindowWithoutTheFolderList() throws {
      continueAfterFailure = false
      guard UIDevice.current.userInterfaceIdiom == .pad else {
        throw XCTSkip("The iPhone has no folder list beside the photo.")
      }
      let fixture = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout/rgb-gradient.png")
      let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-full-width-\(UUID().uuidString)", isDirectory: true)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
      defer { try? FileManager.default.removeItem(at: directory) }
      try FileManager.default.copyItem(
        at: fixture, to: directory.appendingPathComponent(fixture.lastPathComponent))
      let app = XCUIApplication()
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = fixture.lastPathComponent
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = directory.path
      app.launchArguments = ["--uitest-browse"]
      XCUIDevice.shared.orientation = .landscapeLeft
      defer {
        app.terminate()
        XCUIDevice.shared.orientation = .portrait
      }
      app.launch()

      let photo = app.buttons["thumb-rgb-gradient"]
      XCTAssertTrue(photo.waitForExistence(timeout: 30))
      let window = app.windows.firstMatch.frame
      guard window.width >= 768 else {
        throw XCTSkip("Below 768pt the pane shell renders the phone LibraryGrid.")
      }
      let folders = app.buttons["Add folder"].firstMatch
      XCTAssertTrue(folders.waitForExistence(timeout: 10), "Browse lists the folders")

      photo.doubleTap()
      let edit = app.buttons["preview-edit"]
      XCTAssertTrue(edit.waitForExistence(timeout: 10))
      edit.tap()

      let canvas = app.descendants(matching: .any)
        .matching(NSPredicate(format: "label == 'Editor canvas'")).firstMatch
      XCTAssertTrue(canvas.waitForExistence(timeout: 20))
      let editor = app.descendants(matching: .any)["editor-view"].firstMatch.frame
      XCTAssertEqual(editor.minX, window.minX, accuracy: 1)
      XCTAssertEqual(editor.maxX, window.maxX, accuracy: 1)
      XCTAssertEqual(canvas.frame.midX, window.midX, accuracy: 1, "The photo is centred")
      XCTAssertFalse(folders.exists, "The folder list sits beside the editor")
      let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
      shot.name = "iPad editor across the window"
      shot.lifetime = .keepAlways
      add(shot)

      app.editorElement("editor-back").tap()
      let close = app.buttons["preview-back"].firstMatch
      XCTAssertTrue(close.waitForExistence(timeout: 10))
      close.tap()
      XCTAssertTrue(folders.waitForExistence(timeout: 10), "The folder list is back")
    }
  }
#endif
