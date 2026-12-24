// AppShellToolbarTests.swift — Unit tests for AppShellToolbar item visibility (#4326).
//
// Tests that Settings button is visible in Browse mode on Mac/iPad, but hidden
// in Preview and Editor pages.

import MapleCore
import SwiftUI
import XCTest

@testable import Maple
@testable import MapleLibraryUI

@MainActor
final class AppShellToolbarTests: XCTestCase {

  private func makeToolbar(isEditing: Bool) -> AppShellToolbar {
    var displayMode = GridDisplayMode.fill
    let binding = Binding<GridDisplayMode>(
      get: { displayMode },
      set: { displayMode = $0 }
    )
    return AppShellToolbar(
      isEditing: isEditing,
      browseDisplayMode: binding,
      onSettings: {}
    )
  }

  func testSettingsToolbarVisibilityOnDesktop() {
    // In Browse mode on Mac and iPad, Settings is visible in the toolbar.
    let browseToolbar = makeToolbar(isEditing: false)
    XCTAssertTrue(browseToolbar.showsSettingsInToolbar)
    XCTAssertTrue(browseToolbar.showsGridDisplayMode)

    // In Preview and Editor modes on Mac and iPad, Settings is hidden in the toolbar.
    let editingToolbar = makeToolbar(isEditing: true)
    XCTAssertFalse(editingToolbar.showsSettingsInToolbar)
    XCTAssertFalse(editingToolbar.showsGridDisplayMode)
  }
}
