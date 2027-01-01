import MapleLibraryUI

// PhoneLibraryView.swift — the screens of the iPhone library's stack: the
// folder screen at the root, one per pushed folder level, and the editor.
//
// A photo tap appends `.preview(asset)` to `PhoneShell`'s `libraryPath`;
// Preview's Edit button appends `.edit` to the same path. Each back pops one
// level: editor → Preview → folder → parent folder → root.

#if os(iOS)

  import SwiftUI
  import MapleCore
  import MapleDroneUI

  struct PhoneLibraryView: View {
    /// The head and path line of the root screen (nil) or a folder level.
    let header: (FolderLevel?) -> BrowseHeaderModel

    @Binding var browseDisplayMode: GridDisplayMode
    /// The root screen's model. Pushed folder levels carry their own.
    let browseVM: BrowseViewModel
    /// The top level's model: the folder the open photo came from.
    let activeBrowseVM: BrowseViewModel
    @Binding var sessions: [AssetRef.ID: EditSession]
    let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>
    /// The navigation stack (owned by `PhoneShell`). Preview's
    /// Edit button appends `.edit(asset)` to it, so this view needs write access
    /// to push the editor from inside the resolved `.preview` destination.
    @Binding var libraryPath: [LibraryDestination]

    let onGrantPhotosAccess: () -> Void
    let onNavigateFolder: (URL) -> Void
    /// A Library tile tap with the tile's window-space frame (Preview hero).
    var onOpenTile: (AssetRef, CGRect) -> Void = { _, _ in }
    /// Live window-space frame of the selected tile (Preview hero close).
    var onSelectedTileFrameChange: ((CGRect) -> Void)? = nil
    /// The photo whose tile is blanked while the Preview hero carries it.
    var hiddenTileID: AssetRef.ID? = nil
    let onPrimeSession: (AssetRef) async -> Void
    let onPrimeVisibleCell: (AssetRef) async -> Void
    let onReadGridFilterMetadata: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
    let makeEditSession: (AssetRef) -> EditSession
    /// M2: opens the panorama merge view when the user taps "Merge to Panorama…".
    var onMergePanorama: (() -> Void)? = nil
    /// M4: opens the batch metadata editor when the user taps "Edit Metadata…".
    var onEditMetadata: (() -> Void)? = nil
    /// #2641: opens the batch rename sheet when the user taps "Batch Rename…".
    var onBatchRename: (() -> Void)? = nil
    /// #2653: Delete key / "Move to Trash" context-menu item, forwarded
    /// through to BrowseGrid.
    var onTrashAssets: (([AssetRef.ID]) -> Void)? = nil
    var onExport: (([AssetRef]) -> Void)? = nil
    var onMove: (([AssetRef.ID]) -> Void)? = nil
    /// #944: app-level copy/paste/sync-adjustments clipboard, forwarded
    /// through to BrowseGrid.
    var clipboard: AdjustmentClipboard? = nil

    var body: some View {
      libraryScreen(folder: nil)
        // Fast Preview epic §1: a grid tap puts `.preview`
        // in `libraryPath` and Preview's Edit pushes `.edit` on top. Only
        // `.edit` and folder levels reach the stack
        // (`PhoneShell.pushedLibraryPath`); `.preview` is drawn by the
        // hero overlay, with the grid live beneath it.
        .navigationDestination(for: LibraryDestination.self) { destination in
          switch destination {
          case .folder(let level):
            libraryScreen(folder: level)
              .keepsBackSwipe()
          case .preview:
            // Never pushed — see `PhoneShell.pushedLibraryPath`.
            EmptyView()
          case .edit(let ref):
            editor(for: ref)
          case .drone(let model):
            drone(model)
              .keepsBackSwipe()
          }
        }
    }

    /// The root screen, or one pushed folder level.
    private func libraryScreen(folder: FolderLevel?) -> some View {
      let screenVM = folder?.browseVM ?? browseVM
      // Only the top screen drives the Preview hero's tile frames.
      let isTop = screenVM === activeBrowseVM
      return AppShellCenterColumn(
        isFullImage: false,
        selectedSession: nil,
        browseDisplayMode: $browseDisplayMode,
        browseVM: screenVM,
        sessions: $sessions,
        sessionBuffer: sessionBuffer,
        onGrantPhotosAccess: onGrantPhotosAccess,
        onNavigateFolder: onNavigateFolder,
        phone: BrowsePhoneHooks(
          onOpenTile: onOpenTile,
          onSelectedFrameChange: isTop ? onSelectedTileFrameChange : nil,
          hiddenTileID: isTop ? hiddenTileID : nil),
        onOpenEditor: { onOpenTile($0, .null) },
        onPrimeSession: onPrimeSession,
        onPrimeVisibleCell: onPrimeVisibleCell,
        onReadGridFilterMetadata: onReadGridFilterMetadata,
        onFullImageFallback: {},
        onMergePanorama: onMergePanorama,
        onEditMetadata: onEditMetadata,
        onBatchRename: onBatchRename,
        browseHeader: header(folder),
        onTrashAssets: onTrashAssets,
        onExport: onExport,
        onMove: onMove,
        clipboard: clipboard
      )
      .toolbar(.hidden, for: .navigationBar)
    }

    /// The head of the folder the open photo or drone belongs to.
    private var topHeader: BrowseHeaderModel {
      header(LibraryDestination.folderLevels(in: libraryPath).last)
    }

    private func drone(_ model: DroneImportModel) -> some View {
      DroneImportScreen(
        model: model, header: topHeader, isPhone: true, trail: activeBrowseVM.folderTrail
      )
      .toolbar(.hidden, for: .navigationBar)
    }

    private func editor(for ref: AssetRef) -> some View {
      EditorDestination(
        asset: ref,
        filmstripAssets: activeBrowseVM.assets.contains(ref)
          ? activeBrowseVM.arrangedOrder(
            activeBrowseVM.assets, sessions: sessions, includingFolded: true)
          : [ref],
        filmstripSource: activeBrowseVM.currentSource,
        onSelectAsset: { sibling in
          guard sibling.id != ref.id else { return }
          activeBrowseVM.selectedID = sibling.id
          Task { await onPrimeSession(sibling) }
          libraryPath = LibraryDestination.replacingAsset(in: libraryPath, with: sibling)
        },
        makeEditSession: makeEditSession,
        onClose: {
          withTransaction(\.disablesAnimations, true) {
            libraryPath = LibraryDestination.closingEditor(in: libraryPath)
          }
        },
        folders: activeBrowseVM.folderTrail,
        folderTitle: topHeader.title,
        onLeave: { folder in
          if let folder {
            topHeader.onOpenAncestor?(folder)
          } else {
            libraryPath = LibraryDestination.folderEntries(in: libraryPath)
          }
        },
        sessions: $sessions,
        sessionBuffer: sessionBuffer
      )
      .id(ref.id)
    }
  }

#endif
