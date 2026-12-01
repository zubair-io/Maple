// LibrarySidebar+Previews.swift — the sidebar's preview (#139)

import MapleLibrary
import MapleTheme
import MapleUI
import Photos
import SwiftUI
#if os(macOS)
  import AppKit
#endif

// MARK: - Previews
//
// Issue #139 — the full sidebar. Many callback dependencies, but they're
// all closures so a `{ _ in }` stub each makes the preview compile and
// the layout render against the no-saved-folders
// state. PhotoKit authorization is read on `.task` and will likely be
// `.notDetermined` in the preview sandbox.

struct _LibrarySidebarPreviewWrapper: View {
  @State private var selection: LibrarySelection = .none

  var body: some View {
    LibrarySidebar(
      selection: $selection,
      onAddFolder: {},
      onPickFolder: { _ in },
      onRemoveFolder: { _ in },
      onPickAncestor: { _, _ in },
      onCreateFolder: { _, _, _ in },
      onRenameFolder: { _, _, _ in },
      onTrashFolder: { _, _ in },
      onPickPhotosFilter: { _ in },
      onRequestPhotosAccess: {},
      onAddSMB: {},
      onPickSMB: { _ in },
      onCreateSMBFolder: { _, _, _ in }
    )
    .frame(width: 280, height: 700)
  }
}

#Preview("Default") {
  _LibrarySidebarPreviewWrapper()
}
