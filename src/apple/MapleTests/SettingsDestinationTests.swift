import MapleCore
import XCTest

@testable import Maple

final class SettingsDestinationTests: XCTestCase {
  func testAllTabsBelongToExpectedSections() {
    XCTAssertEqual(SettingsTab.general.section, .general)
    XCTAssertEqual(SettingsTab.pano.section, .general)
    XCTAssertEqual(SettingsTab.sources.section, .files)
    XCTAssertEqual(SettingsTab.about.section, .app)
    XCTAssertEqual(SettingsTab.mapleUIGallery.section, .app)
  }

  func testAccessibilityIdentifiers() {
    XCTAssertEqual(SettingsTab.sources.accessibilityIdentifier, "settings.tab.sources")
    XCTAssertEqual(SettingsTab.pano.accessibilityIdentifier, "settings.tab.pano")
    XCTAssertEqual(SettingsTab.about.accessibilityIdentifier, "settings.tab.about")
    XCTAssertNil(SettingsTab.general.accessibilityIdentifier)
  }

  func testAllSectionsCoverAllTabs() {
    let allTabsFromSections = SettingsSection.allCases.flatMap { section in
      SettingsTab.allCases.filter { $0.section == section }
    }
    XCTAssertEqual(allTabsFromSections.count, SettingsTab.allCases.count)
  }
}
