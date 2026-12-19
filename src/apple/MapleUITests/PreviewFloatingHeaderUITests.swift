import XCTest

#if os(iOS) && targetEnvironment(simulator)
  import UIKit

  /// Preview's Close and Info float over the photo at the top of the iPad
  /// pane shell, with no navigation bar above them (#5435, Airport 5.4).
  final class PreviewFloatingHeaderUITests: XCTestCase {
    func testPreviewHeaderFloatsAtTopOverPhotoOnIPad() throws {
      continueAfterFailure = false
      guard UIDevice.current.userInterfaceIdiom == .pad else {
        throw XCTSkip("The iPhone shell already hides its navigation bar for Preview.")
      }
      let fixture = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout/rgb-gradient.png")
      let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-preview-header-\(UUID().uuidString)", isDirectory: true)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
      defer { try? FileManager.default.removeItem(at: directory) }
      try FileManager.default.copyItem(
        at: fixture, to: directory.appendingPathComponent(fixture.lastPathComponent))
      let app = XCUIApplication()
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = fixture.lastPathComponent
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = directory.path
      app.launch()
      defer { app.terminate() }

      let editorBack = app.buttons["editor-back"]
      XCTAssertTrue(editorBack.waitForExistence(timeout: 30))
      editorBack.tap()
      let close = app.buttons["preview-back"]
      XCTAssertTrue(close.waitForExistence(timeout: 20))
      let image = app.descendants(matching: .any)["preview-image"].firstMatch
      XCTAssertTrue(image.waitForExistence(timeout: 10))
      let window = app.windows.firstMatch.frame

      XCTAssertLessThan(
        close.frame.minY - window.minY, 60,
        "Only the status-bar inset may sit above Close; no navigation bar row")
      XCTAssertLessThan(
        image.frame.minY - window.minY, 60,
        "The photo area must start at the status-bar inset, behind Close")
      for id in ["preview-back", "preview-edit", "preview-info"] {
        XCTAssertFalse(app.buttons[id].label.isEmpty, "\(id) keeps its accessibility label")
        XCTAssertTrue(app.buttons[id].isHittable)
      }
      XCTAssertGreaterThan(
        app.buttons["preview-edit"].frame.minY, window.midY, "Edit sits in the bar at the foot")
      let attachment = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
      attachment.name = "iPad Preview top controls"
      attachment.lifetime = .keepAlways
      add(attachment)
    }
  }
#endif
