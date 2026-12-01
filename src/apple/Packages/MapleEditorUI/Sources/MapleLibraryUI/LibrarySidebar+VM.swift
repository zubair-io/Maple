// LibrarySidebar+VM.swift — pure section-visibility rules for the sidebar
// (#2925).
//
// The rule: a source section the user has nothing connected in does not
// appear. Registering and reconnecting sources lives on Settings → Sources
// (`LibrarySourcesSettingsView`), so hiding a section no longer strands
// anything — which is what made the old "No local folders / Add one"
// placeholder and the childless "Network (SMB)" row necessary.
//
// Pattern (issue #192): a sibling `+VM.swift` holding the derivations,
// unit-testable in isolation. This file MUST NOT `import SwiftUI` — a grep
// gate in CI enforces it.

import Foundation
import MapleLibrary

/// Namespace for pure `LibrarySidebar` derivations.
enum LibrarySidebarVM {

  /// Local folders. Nothing saved → no section.
  static func showsFoldersSection(savedFolderCount: Int) -> Bool {
    savedFolderCount > 0
  }

  /// Connections (SMB shares and Immich servers, #6259). With neither saved
  /// it was a disclosure row that opened onto nothing.
  static func showsConnectionsSection(savedShareCount: Int, immichServerCount: Int = 0) -> Bool {
    savedShareCount > 0 || immichServerCount > 0
  }

  /// Photos Library is never hidden. It is the only route to the
  /// permission panel that grants access (#2454), and an unauthorized
  /// library reports zero photos — so a count-based rule would hide the
  /// section precisely when the user needs it, with no way back. Exists
  /// as a named function rather than a comment at the call site so the
  /// exception is visible to anyone extending the rule above.
  static var showsPhotosSection: Bool { true }
}
