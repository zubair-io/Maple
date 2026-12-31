import MapleLibrary
import SwiftUI

/// What the phone's folder screen needs beyond the pane's: the photo grows out
/// of its own tile, and shrinks back into it.
public struct BrowsePhoneHooks {
  let onOpenTile: (AssetRef, CGRect) -> Void
  /// Live window-space frame of the selected photo's tile.
  let onSelectedFrameChange: ((CGRect) -> Void)?
  /// The photo whose tile is blank while the opened photo carries it.
  let hiddenTileID: AssetRef.ID?

  public init(
    onOpenTile: @escaping (AssetRef, CGRect) -> Void,
    onSelectedFrameChange: ((CGRect) -> Void)? = nil,
    hiddenTileID: AssetRef.ID? = nil
  ) {
    self.onOpenTile = onOpenTile
    self.onSelectedFrameChange = onSelectedFrameChange
    self.hiddenTileID = hiddenTileID
  }
}

extension BrowseGrid {
  var isPhone: Bool { header?.style == .phone }

  func selectionActions(shown: [AssetRef], all: [AssetRef]) -> SelectionActions {
    var actions = SelectionActions(vm: vm, shown: shown, all: all, dimsUnsupported: isPhone)
    actions.onExport = onExport ?? onExportRecipes.map { recipes in { _ in recipes() } }
    actions.onMove = onMove
    actions.onEditMetadata = onEditMetadata
    actions.metadataHost = metadataHost
    actions.onBatchRename = onBatchRename
    if let clipboard {
      actions.onCopySettings = copyAdjustments
      actions.onPasteSettings = pasteAdjustments
      actions.onSyncSettings = syncSettings
      actions.canPaste = clipboard.hasContents
      actions.canSync = canSyncSettings
    }
    actions.onMergePanorama = onMergePanorama
    // Elsewhere the Delete key and a tile's own menu move photos to the Trash.
    if isPhone, onTrashAssets != nil { actions.onTrash = { trashCandidates = $0 } }
    actions.onEditCulling = { photos, edit in
      await SelectionCulling.apply(
        edit, to: photos, session: { sessions[$0] ?? sessionBuffer.session(for: $0) },
        prime: onPrimeVisibleCell)
    }
    return actions
  }

  #if os(iOS)
    /// A tap on a tile. The tapped photo becomes the one Sync copies from, and
    /// the grid stays put: moving the tile would move where the photo opens from.
    func tapPhoneTile(_ asset: AssetRef, frame: CGRect, phone: BrowsePhoneHooks) {
      selectionAnchorID = asset.id
      vm.selectedID = asset.id
      UISelectionFeedbackGenerator().selectionChanged()
      if vm.isSelecting {
        vm.toggleSelected(asset.id)
      } else if !hostSlots.hostOpens(asset) {
        phone.onOpenTile(asset, frame)
      }
    }
  #endif

  /// Whether the selection moved because of a tap on this grid's own tile.
  func takesOwnTap(_ id: AssetRef.ID) -> Bool {
    guard isPhone else { return false }
    defer { selectionAnchorID = nil }
    return selectionAnchorID == id
  }
}
