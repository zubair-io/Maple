// SecondAppMapScreen.swift — a screen of the second app's own with no
// folder grid, under Maple's browse header: the sidebar toggle, the title,
// the app's search and Settings sit where they do over the grid. An app that
// opens its navigation and Settings elsewhere passes nil to leave them out.

import MapleLibraryUI
import SwiftUI

public struct SecondAppMapScreen: View {
  let isSidebarVisible: Bool
  let onSearch: (() -> Void)?
  let onSettings: (() -> Void)?
  let onToggleSidebar: (() -> Void)?

  public init(
    isSidebarVisible: Bool, onSearch: (() -> Void)?, onSettings: (() -> Void)?,
    onToggleSidebar: (() -> Void)?
  ) {
    self.isSidebarVisible = isSidebarVisible
    self.onSearch = onSearch
    self.onSettings = onSettings
    self.onToggleSidebar = onToggleSidebar
  }

  public var body: some View {
    Color.clear
      .overlay { Text("Where the photos were taken") }
      .floatingBrowseHeader(
        BrowseHeaderModel(
          title: "Map", displayMode: nil, onBack: nil, isSidebarVisible: isSidebarVisible,
          onSearch: onSearch, onSettings: onSettings, onToggleSidebar: onToggleSidebar))
  }
}
