// BrowseGrid+TrashReveal.swift — moving the grid's selection to the trash (#2653) and
// revealing it in Finder (#2658).

import MapleLibrary
import MapleCanvasUI
import MapleTheme
import MapleUI
import SwiftUI
import os

#if os(macOS)
  import AppKit
#endif

extension BrowseGrid {
  // MARK: - Trash (#2653)

  /// The grid's current selection — multi-select checked set, or just
  /// the focused single asset. Same shape as the drag-payload "active
  /// selection" computation above.
  func activeSelectionIDs() -> [AssetRef.ID] {
    let visible = Set(
      (onReadGridFilterMetadata == nil ? vm.assets : vm.gridAssets(sessions: sessions)).map(\.id))
    return vm.isSelecting
      ? vm.selectedIDs.filter { visible.contains($0) }
      : vm.selectedID.flatMap { visible.contains($0) ? [$0] : nil } ?? []
  }

  /// "Move to Trash" context-menu item for one cell. If the right-clicked
  /// asset is part of a larger active multi-selection, the whole
  /// selection trashes together (matching the drag-payload's "multi-select
  /// carries the whole selection" rule); otherwise just this one asset.
  /// Label wording surfaces the design doc's platform asymmetry (macOS
  /// Filesystem → the real OS Trash) directly at the point of action,
  /// rather than only after the fact in the result sheet.
  @ViewBuilder
  func trashMenuItem(for asset: AssetRef, onTrashAssets: @escaping ([AssetRef.ID]) -> Void)
    -> some View
  {
    let row = trashRow(for: asset, onTrashAssets: onTrashAssets)
    if let action = row.action {
      Button(role: .destructive, action: action) {
        Label {
          Text(row.title)
        } icon: {
          MuiIcon(name: "delete", size: .sm)
        }
      }
      .accessibilityIdentifier(row.identifier)
    } else {
      Text(row.title)
    }
  }

  func trashRow(for asset: AssetRef, onTrashAssets: @escaping ([AssetRef.ID]) -> Void)
    -> PhotoMenuRow
  {
    let isInPhotos =
      vm.currentSource is PhotoKitSource || asset.thumbnailProvenance == .photoKit
    return PhotoMenuRow(
      title: isInPhotos
        ? "Photos Library items can't be trashed from Maple" : trashMenuTitle(for: asset),
      symbol: "trash", isDestructive: true,
      identifier: "browseGrid.trash.\(asset.displayName)",
      action: isInPhotos
        ? nil
        : {
          let active = activeSelectionIDs()
          let ids = active.contains(asset.id) && active.count > 1 ? active : [asset.id]
          onTrashAssets(ids)
        })
  }

  private func trashMenuTitle(for asset: AssetRef) -> String {
    #if os(macOS)
      let isLocalFilesystem =
        asset.primaryURL != nil && !(vm.currentSource is SMBSource)
      return isLocalFilesystem ? "Move to Trash (Finder)" : "Move to Trash"
    #else
      return "Move to Trash"
    #endif
  }

  // MARK: - Reveal in Finder (#2658)

  #if os(macOS)
    /// True only for a local-filesystem asset — the only case with a real
    /// on-disk `primaryURL` Finder can point at. Delegates to
    /// `AssetRef.isRevealEligible` (RevealInFileManagerSelection.swift,
    /// MapleCore) rather than re-deriving the check inline, so the same
    /// rule PhotoKit/SMB assets fall out of is covered by
    /// `RevealInFileManagerSelectionTests` and can't drift between the
    /// view and its test.
    func revealEligible(_ asset: AssetRef) -> Bool {
      asset.isRevealEligible
    }

    /// "Reveal in Finder" context-menu item. Mirrors `trashMenuItem`'s
    /// multi-select rule: if the right-clicked asset is part of a larger
    /// active selection, every eligible selected asset reveals together
    /// via `activateFileViewerSelecting`'s array form — one Finder window,
    /// every item highlighted — otherwise just this one. The actual
    /// selection → URLs derivation is `RevealInFileManagerSelection.urls`
    /// (MapleCore, unit-tested) rather than an inline filter here — it
    /// already converts the id list to a `Set` before filtering
    /// `vm.assets`, so a select-all-then-Reveal on a large library stays
    /// O(librarySize) instead of O(librarySize × selectionSize).
    @ViewBuilder
    func revealMenuItem(for asset: AssetRef) -> some View {
      Button {
        let active = activeSelectionIDs()
        let ids = active.contains(asset.id) && active.count > 1 ? active : [asset.id]
        let urls = RevealInFileManagerSelection.urls(for: Set(ids), in: vm.assets)
        guard !urls.isEmpty else { return }
        NSWorkspace.shared.activateFileViewerSelecting(urls)
      } label: {
        Label {
          Text("Reveal in Finder")
        } icon: {
          MuiIcon(name: "folder", size: .sm)
        }
      }
      .accessibilityIdentifier("browseGrid.revealInFinder.\(asset.displayName)")
    }

    /// Copies the whole active selection when the right-clicked tile is in it.
    func copyMenuItem(for asset: AssetRef) -> some View {
      CopyPhotosMenuItem(identifier: "browseGrid.copy.\(asset.displayName)") {
        let active = activeSelectionIDs()
        let ids = Set(active.contains(asset.id) && active.count > 1 ? active : [asset.id])
        return vm.assets.filter { ids.contains($0.id) }
      }
    }
  #endif
}
