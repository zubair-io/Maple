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

  /// What this app adds to Maple's library views: its own line above a
  /// folder's photos and under the folder's row, a strip beside the grid,
  /// a photo tap it handles itself, and its own listing of a folder that
  /// holds only folders.
  private var hostSlots: LibraryHostSlots {
    LibraryHostSlots(
      folderHeader: { folder in
        AnyView(
          VStack(alignment: .leading) {
            Text(folder.lastPathComponent)
            if browse.assets.isEmpty {
              ForEach(browse.subfolders, id: \.self) { Text($0.lastPathComponent) }
            }
          })
      },
      hidesSubfolders: { _ in browse.assets.isEmpty },
      gridContainer: { grid in
        AnyView(
          HStack(spacing: 0) {
            grid
            Text(browse.currentFolderURL?.lastPathComponent ?? "No folder").frame(width: 120)
          })
      },
      onOpenAsset: { asset in
        guard browse.currentFolderURL != nil else { return false }
        previewing = asset
        return true
      },
      selectedFolderAccessory: { folder, depth in
        AnyView(Text(folder.lastPathComponent).padding(.leading, CGFloat(depth) * 12))
      })
  }

  public var body: some View {
    HStack(spacing: 0) {
      sourcesTree.frame(width: 260)
      BrowseGrid(
        vm: browse, sessions: $sessions, sessionBuffer: sessionBuffer,
        onOpenEditor: { previewing = $0 })
      DetailPanel(session: browse.selectedID.flatMap { sessions[$0] }).frame(width: 300)
    }
    .environment(\.libraryHostSlots, hostSlots)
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
