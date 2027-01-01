// PreviewMovieUITests.swift — a movie plays in Preview and never reaches the
// editor, which can't open one. Runs on an iPhone and an iPad simulator.

import XCTest

#if os(iOS) && targetEnvironment(simulator)
  import UIKit

  final class PreviewMovieUITests: XCTestCase {
    private var root: URL!
    private var app: XCUIApplication!

    override func setUpWithError() throws {
      continueAfterFailure = false
      let fixtures = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("Fixtures/layout")
      root = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-movie-\(UUID().uuidString)", isDirectory: true)
      try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
      for (fixture, name) in [("rgb-gradient.png", "a-photo.png"), ("movie.mp4", "b-movie.mp4")] {
        try FileManager.default.copyItem(
          at: fixtures.appendingPathComponent(fixture), to: root.appendingPathComponent(name))
      }
    }

    /// Opens `fixture` in the editor, or its folder with `--uitest-browse`.
    private func launch(_ fixture: String, _ arguments: String...) {
      app = XCUIApplication()
      app.launchEnvironment["MAPLE_UITEST_FIXTURE"] = fixture
      app.launchEnvironment["MAPLE_UITEST_FIXTURE_ROOT"] = root.path
      app.launchArguments = arguments
      app.launch()
    }

    override func tearDownWithError() throws {
      app?.terminate()
      if let root { try? FileManager.default.removeItem(at: root) }
    }

    func testAMovieFillsPreviewAndOffersNoEdit() throws {
      launch("a-photo.png", "--uitest-browse")
      open("b-movie")
      let movie = app.editorElement("preview-video")
      XCTAssertTrue(movie.waitForExistence(timeout: 10))
      XCTAssertTrue(app.editorElement("preview-stars").waitForExistence(timeout: 10))
      attach("Movie in Preview")
      XCTAssertEqual(movie.frame, app.windows.firstMatch.frame, "The movie has the whole window")
      XCTAssertFalse(app.buttons["preview-edit"].exists, "Edit is offered on a movie")
    }

    func testOpeningTheEditorOnAMovieLandsOnItsPreview() throws {
      launch("b-movie.mp4")
      let landed = app.editorElement("preview-video").waitForExistence(timeout: 20)
      attach("Movie opened in the editor")
      XCTAssertTrue(landed, "The movie does not show in Preview")
      XCTAssertFalse(app.editorElement("editor-view").exists, "The editor opened a movie")
    }

    func testAPhotoKeepsEdit() throws {
      launch("a-photo.png", "--uitest-browse")
      open("a-photo")
      XCTAssertTrue(app.buttons["preview-edit"].waitForExistence(timeout: 10))
    }

    private func open(_ name: String) {
      let tile = app.descendants(matching: .any)["thumb-\(name)"].firstMatch
      XCTAssertTrue(tile.waitForExistence(timeout: 30), "\(name) never listed")
      if UIDevice.current.userInterfaceIdiom == .pad { tile.doubleTap() } else { tile.tap() }
    }

    private func attach(_ name: String) {
      let shot = XCTAttachment(screenshot: app.screenshot())
      shot.name = name
      shot.lifetime = .keepAlways
      add(shot)
    }
  }
#endif
