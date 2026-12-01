// AppShell+Previews.swift — previews of the root composition view.

import SwiftUI

// MARK: - Previews
//
// Issue #139 — root composition view. The empty BrowseViewModel state
// drives the no-source layout.

#Preview("Default") {
  AppShell()
    .frame(width: 1100, height: 720)
}
