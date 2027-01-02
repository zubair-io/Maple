import MapleLibrary
import SwiftUI

/// What can be done with the checked photos: the selecting bar holds the few
/// used most, More the rest. A nil action has no route here and is left out.
@MainActor
struct SelectionActions {
  let vm: BrowseViewModel
  /// What Select All checks: the photos on screen.
  let shown: [AssetRef]
  /// Every checked photo, those in folded days too, as each batch action
  /// takes them.
  let selected: [AssetRef]
  /// The phone dims what a source can't do; elsewhere the action's own sheet
  /// explains it.
  let dimsUnsupported: Bool
  var onExport: (([AssetRef]) -> Void)? = nil
  var onMove: (([AssetRef.ID]) -> Void)? = nil
  var onEditMetadata: (() -> Void)? = nil
  var metadataHost: BatchMetadataHost? = nil
  var onBatchRename: (() -> Void)? = nil
  var onCopySettings: (() -> Void)? = nil
  var onPasteSettings: (() -> Void)? = nil
  var onSyncSettings: (() -> Void)? = nil
  var canPaste = false
  var canSync = false
  var onMergePanorama: (() -> Void)? = nil
  /// Asks before anything moves to the Trash.
  var onTrash: (([AssetRef.ID]) -> Void)? = nil
  /// Rates or flags the photos, and says how many could not be written.
  var onEditCulling: (@MainActor ([AssetRef], @escaping (inout CullingState) -> Void) async -> Int)?

  init(
    vm: BrowseViewModel, shown: [AssetRef], all: [AssetRef]? = nil, dimsUnsupported: Bool
  ) {
    self.vm = vm
    self.shown = shown
    self.selected = vm.selectedAssets(in: all ?? shown)
    self.dimsUnsupported = dimsUnsupported
  }

  var countLabel: String { selected.isEmpty ? "None selected" : "\(selected.count) selected" }

  var canExport: Bool {
    !selected.isEmpty
      && (!dimsUnsupported || selected.allSatisfy { !$0.isVideo && !$0.isAudio && !$0.isStub })
  }

  /// Batch metadata writes file and Photos library sidecars, and the photos the
  /// host app writes itself.
  private var canEditMetadata: Bool {
    !selected.isEmpty
      && (!dimsUnsupported
        || selected.allSatisfy {
          $0.primaryURL != nil || ($0.thumbnailProvenance == .photoKit && $0.stableID != nil)
            || metadataHost?.handles($0) == true
        })
  }

  var canRenameOrMove: Bool {
    SelectionFileCapability.canRenameOrMove(selected, from: vm.currentSource)
  }

  var canMergePanorama: Bool { selected.count >= 2 && canExport }

  private var canTransferSettings: Bool {
    !selected.isEmpty
      && (!dimsUnsupported || selected.allSatisfy { $0.adjustmentTransferTarget != nil })
  }

  private var allSelected: Bool {
    !shown.isEmpty && shown.allSatisfy { vm.selectedIDs.contains($0.id) }
  }

  var rows: [BrowseMenuRow] {
    let selectAll = BrowseMenuRow(
      id: "select-all", name: allSelected ? "Deselect All" : "Select All",
      isEnabled: !shown.isEmpty
    ) { [vm, shown, allSelected] in
      vm.selectedIDs = allSelected ? [] : vm.selectedIDs.union(shown.map(\.id))
    }
    let clear = BrowseMenuRow(id: "clear-selection", name: "Clear the Selection") { [vm] in
      vm.clearSelection()
    }
    return [
      selectAll,
      selected.isEmpty || allSelected ? nil : clear,
      onMove.map { move in
        BrowseMenuRow(id: "move-to", name: "Move to…", isEnabled: canRenameOrMove) {
          [selected] in move(selected.map(\.id))
        }
      },
      onMergePanorama.map {
        BrowseMenuRow(
          id: "merge-panorama", name: "Merge to Panorama…",
          isEnabled: canMergePanorama, action: $0)
      },
      onEditMetadata.map {
        BrowseMenuRow(
          id: "edit-metadata", name: "Edit Metadata…", isEnabled: canEditMetadata, action: $0)
      },
      onBatchRename.map {
        BrowseMenuRow(
          id: "batch-rename", name: "Batch Rename…",
          isEnabled: dimsUnsupported ? canRenameOrMove : !selected.isEmpty, action: $0)
      },
      onCopySettings.map {
        BrowseMenuRow(
          id: "copy-settings", name: "Copy Settings",
          isEnabled: shown.contains { $0.id == vm.selectedID }, action: $0)
      },
      onPasteSettings.map {
        BrowseMenuRow(
          id: "paste-settings", name: "Paste Settings…",
          isEnabled: canPaste && canTransferSettings, action: $0)
      },
      onSyncSettings.map {
        BrowseMenuRow(
          id: "sync-settings", name: "Sync Settings…",
          isEnabled: canSync && canTransferSettings, action: $0)
      },
      onTrash.map { trash in
        BrowseMenuRow(id: "move-to-trash", name: "Move to Trash…", isEnabled: canRenameOrMove) {
          [selected] in trash(selected.map(\.id))
        }
      },
    ].compactMap { $0 }
  }
}

/// Rates or flags photos through their own edit sessions, so a photo never
/// scrolled to still merges over its saved settings. Holds each session until
/// its sidecar is written, so leaving the folder cannot drop the change.
@MainActor
enum SelectionCulling {
  static func apply(
    _ edit: @escaping (inout CullingState) -> Void, to assets: [AssetRef],
    session: @escaping (AssetRef.ID) -> EditSession?, prime: ((AssetRef) async -> Void)?
  ) async -> Int {
    var changed: [EditSession] = []
    for asset in assets {
      if session(asset.id) == nil { await prime?(asset) }
      await attempt {
        guard let open = session(asset.id) else { throw CocoaError(.fileReadUnknown) }
        try await open.setCulling(edit)
        changed.append(open)
      }
    }
    var saved = 0
    for open in changed {
      await attempt {
        try await open.flushPendingSidecarWriteConfirmed()
        saved += 1
      }
    }
    return assets.count - saved
  }

  private static func attempt(_ step: () async throws -> Void) async {
    do {
      try await step()
    } catch {
      browseGridLogger.error("rating not saved: \(error.localizedDescription, privacy: .public)")
    }
  }
}

/// Asks before photos move to the Trash.
struct SelectionTrashPrompt: ViewModifier {
  @Binding var candidates: [AssetRef.ID]
  let vm: BrowseViewModel
  let onTrash: (([AssetRef.ID]) -> Void)?

  func body(content: Content) -> some View {
    content.confirmationDialog(
      candidates.count == 1
        ? "Move 1 photo to Trash?" : "Move \(candidates.count) photos to Trash?",
      isPresented: Binding(get: { !candidates.isEmpty }, set: { if !$0 { candidates = [] } }),
      titleVisibility: .visible, presenting: candidates
    ) { asked in
      Button("Move to Trash", role: .destructive) {
        let here = Set(vm.assets.map(\.id))
        let stillHere = asked.filter { here.contains($0) }
        if !stillHere.isEmpty { onTrash?(stillHere) }
      }
    }
  }
}
