// SecondAppLibrary.swift — the library's parts, arranged by an app that is
// not Maple. How they are laid out and navigated between is the app's own.

import MapleLibrary
import MapleLibraryUI
import SwiftUI

/// Sources tree, browse grid and detail panel side by side, with the fast
/// preview over them for the selected photo.
public struct SecondAppLibrary: View {
  @State private var browse = BrowseViewModel()
  @State private var selection: LibrarySelection = .none
  @State private var sessions: [AssetRef.ID: EditSession] = [:]
  @State private var sessionBuffer = BrowseSessionBuffer<AssetRef.ID, EditSession>()
  @State private var previewing: AssetRef?
  let onEdit: (AssetRef) -> Void

  public init(onEdit: @escaping (AssetRef) -> Void) {
    self.onEdit = onEdit
  }

  public var body: some View {
    HStack(spacing: 0) {
      sourcesTree.frame(width: 260)
      BrowseGrid(
        vm: browse, sessions: $sessions, sessionBuffer: sessionBuffer,
        onOpenEditor: { previewing = $0 })
      DetailPanel(session: browse.selectedID.flatMap { sessions[$0] }).frame(width: 300)
    }
    .overlay {
      if let asset = previewing {
        PreviewView(
          asset: asset, assets: browse.assets, source: browse.currentSource, sessions: $sessions,
          onDismiss: { previewing = nil }, onEdit: onEdit, onSelectAsset: { previewing = $0 })
      }
    }
  }

  private var sourcesTree: some View {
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
      onCreateSMBFolder: { _, _, _ in })
  }
}
