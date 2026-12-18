// FilmPanelUITests.swift — presence/reachability gate for the Film widget
// (#2683).
//
// The Film dock button reveals FilmSection in the shared stacked inspector
// at every MapleLayout (#3252).

import XCTest

// Same `os(macOS)` gate as `MapleUITests` / `ToneCurvePanelUITests`:
// `MapleAppDriver` drives AppKit / XCUIApplication, so the target still
// compiles for the iOS Simulator (which `PanoOrtSelftestUITests` needs).
#if os(macOS)
  final class FilmPanelUITests: XCTestCase {
    override func setUpWithError() throws {
      continueAfterFailure = false
    }

    /// Pin the versioned Portra ID independently of the generated catalog.
    private static let knownLookID = "sim_portra_400_135_c41_v1"

    /// A black-and-white LUT found only in Legacy Looks.
    private static let otherCategoryLookID = "black_white_agfa_apx_100"
    private static let otherCategoryLookName = "Agfa APX 100"

    /// Arm the Film tool and return the running app, or skip when the
    /// fixture is absent (mirrors every other harness in this target).
    private func launchWithFilmArmed(showLegacy: Bool) throws -> XCUIApplication {
      let fixture = try UITestFixtureRoot.locate("test_0017.dng", file: #filePath, line: #line)
      let driver = try MapleAppDriver.launch(
        fixtureURL: fixture, launchArguments: [
          "-ApplePersistenceIgnoreState", "YES", "-editor.showLegacyFilmLooks", showLegacy ? "YES" : "NO"
        ]
      )
      // Keep the staged RAW alive through selection and the follow-up render.
      addTeardownBlock { driver.cleanupStagedFixture() }
      let app = driver.app
      if !app.windows.firstMatch.waitForExistence(timeout: 5) {
        app.menuBarItems["File"].click()
        app.menuItems["New Window"].click()
      }
      let ready = app.descendants(matching: .any).matching(
        NSPredicate(format: "identifier == 'canvas-render-ready' OR (label == 'Editor canvas' AND value == 'canvas-render-ready')")
      ).firstMatch
      XCTAssertTrue(ready.waitForExistence(timeout: 30), app.debugDescription)
      let filmButton = app.buttons["editor-dock-tool-filmLook"]
      XCTAssertTrue(
        filmButton.waitForExistence(timeout: 10),
        "Film dock button missing — the film tool lost its only route "
          + "into the shared adjustments panel."
      )
      filmButton.click()
      return app
    }

    func testFilmPanelOpensWithFeaturedLooks() throws {
      let app = try launchWithFilmArmed(showLegacy: false)
      XCTAssertTrue(app.buttons["film-look-row-\(Self.knownLookID)"].waitForExistence(timeout: 10))
      XCTAssertFalse(app.buttons["film-category-featured"].exists)
      let simulations = app.buttons.matching(
        NSPredicate(format: "identifier BEGINSWITH 'film-look-row-sim_'")
      ).allElementsBoundByIndex
      XCTAssertEqual(Set(simulations.map { $0.identifier }).count, 10)
      XCTAssertTrue(app.buttons["film-look-none"].exists)
      XCTAssertTrue(app.buttons["film-look-row-\(Self.knownLookID)"].exists)
      XCTAssertFalse(app.buttons["film-look-row-\(Self.otherCategoryLookID)"].exists)
      XCTAssertFalse(app.otherElements["slider-film-strength"].exists)
    }

    func testHidingLegacyKeepsSimulationsAndClearAvailable() throws {
      let app = try launchWithFilmArmed(showLegacy: false)
      XCTAssertTrue(app.buttons["film-look-row-\(Self.knownLookID)"].waitForExistence(timeout: 10))
      XCTAssertTrue(app.buttons["film-look-none"].exists)
      XCTAssertFalse(app.buttons["film-category-black_white"].exists)
      XCTAssertFalse(app.buttons["film-category-color_negative"].exists)
    }

    func testLegacyLooksRetainCategoryBrowsing() throws {
      let app = try launchWithFilmArmed(showLegacy: true)
      app.buttons["film-category-black_white"].click()
      let legacyBlackWhite = app.buttons["film-look-row-\(Self.otherCategoryLookID)"]
      XCTAssertTrue(legacyBlackWhite.waitForExistence(timeout: 10))
      XCTAssertEqual(legacyBlackWhite.label, "\(Self.otherCategoryLookName) film look")
      app.buttons["film-category-color_negative"].click()
      XCTAssertTrue(app.buttons["film-look-none"].exists)
      XCTAssertFalse(legacyBlackWhite.exists)
      XCTAssertTrue(app.buttons["film-look-row-color_negative_kodak_portra_400"].exists)
      app.buttons["film-category-featured"].click()
      XCTAssertTrue(app.buttons["film-look-row-\(Self.knownLookID)"].exists)
    }

    func testSelectingALookRevealsTheStrengthSlider() throws {
      let app = try launchWithFilmArmed(showLegacy: true)

      let knownRow = app.buttons["film-look-row-\(Self.knownLookID)"]
      XCTAssertTrue(knownRow.waitForExistence(timeout: 10))
      knownRow.click()

      let slider = app.otherElements["slider-film-strength"]
      XCTAssertTrue(
        slider.waitForExistence(timeout: 10),
        "Strength slider did not appear after selecting a look."
      )
      XCTAssertEqual(slider.label, "Strength")
      let grain = app.otherElements["slider-film-grain"]
      XCTAssertTrue(grain.waitForExistence(timeout: 10))
      XCTAssertEqual(grain.label, "Film Grain")
      // Persistence is verified with a writable RAW copy in FilmStrengthCommitTests.
      grain.click()
      grain.typeKey(.end, modifierFlags: [])
      grain.typeKey(.home, modifierFlags: [])
      grain.doubleClick()
      app.buttons["film-category-black_white"].click()
      app.buttons["film-look-row-\(Self.otherCategoryLookID)"].click()
      XCTAssertFalse(grain.exists)
      XCTAssertTrue(slider.exists)
    }
  }
#endif  // os(macOS)
