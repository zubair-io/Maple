#if os(iOS)
  import MapleLibrary
  import SwiftUI

  /// Keeps the phone's settings transfer sheet and durable progress alive when
  /// checked selection ends. The connected library is the same scoped writer
  /// used by desktop Browse; neither action writes to an unverified source.
  struct PhoneSelectionControls: View {
    let vm: BrowseViewModel
    let displayedAssets: [AssetRef]
    let clipboard: AdjustmentClipboard?
    let onMergePanorama: (() -> Void)?
    let onEditMetadata: (() -> Void)?
    let onBatchRename: (() -> Void)?
    let onTrashAssets: (([AssetRef.ID]) -> Void)?
    let onExport: (([AssetRef]) -> Void)?
    let onMove: (([AssetRef.ID]) -> Void)?
    let onEditCulling: @MainActor ([AssetRef], @escaping (inout CullingState) -> Void) async -> Int

    @Environment(\.batchAdjustmentLibrary) private var batchLibrary
    @Environment(\.batchMetadataHost) private var metadataHost
    @State private var adjustmentDraft: AdjustmentTransferDraft?

    @State private var trashCandidates: [AssetRef.ID] = []

    private var actions: SelectionActions {
      var actions = SelectionActions(vm: vm, shown: displayedAssets, dimsUnsupported: true)
      actions.onExport = onExport
      actions.onMove = onMove
      actions.onEditMetadata = onEditMetadata
      actions.metadataHost = metadataHost
      actions.onBatchRename = onBatchRename
      actions.onPasteSettings = clipboard != nil ? pasteSettings : nil
      actions.onSyncSettings = clipboard != nil ? syncSettings : nil
      actions.canPaste = canPaste
      actions.canSync = canSync
      actions.onMergePanorama = onMergePanorama
      if onTrashAssets != nil { actions.onTrash = { trashCandidates = $0 } }
      actions.onEditCulling = onEditCulling
      return actions
    }

    private var canPaste: Bool {
      guard let library = batchLibrary, let contents = clipboard?.contents,
        contents.scopeID == library.id
      else { return false }
      return !vm.selectedAssets(in: displayedAssets).isEmpty
    }

    private var canSync: Bool {
      guard batchLibrary != nil,
        let source = displayedAssets.first(where: { $0.id == vm.selectedID }),
        source.adjustmentTransferTarget != nil
      else { return false }
      return vm.selectedAssets(in: displayedAssets).contains { $0.id != source.id }
    }

    var body: some View {
      VStack(alignment: .leading, spacing: 8) {
        if let controller = clipboard?.batchTransfers {
          BatchAdjustmentProgressView(controller: controller, library: batchLibrary)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12))
        }
        if vm.isSelecting {
          SelectionBar(actions: actions, showsMore: true)
        }
      }
      .modifier(
        SelectionTrashPrompt(candidates: $trashCandidates, vm: vm, onTrash: onTrashAssets)
      )
      .sheet(item: $adjustmentDraft) { draft in
        AdjustmentGroupPickerSheet(
          draft: draft,
          onApply: { request in
            adjustmentDraft = nil
            guard let controller = clipboard?.batchTransfers else { return }
            Task {
              await controller.start(
                request: request, targets: draft.targets, library: draft.library)
            }
          },
          onCancel: { adjustmentDraft = nil }
        )
      }
    }

    private func pasteSettings() {
      guard let source = clipboard?.contents else { return }
      presentTransfer(source: source, assets: vm.selectedAssets(in: displayedAssets))
    }

    private func syncSettings() {
      guard let clipboard,
        let source = displayedAssets.first(where: { $0.id == vm.selectedID })
      else { return }
      guard let library = batchLibrary else {
        clipboard.batchTransfers.error = "Open a single library or folder to sync settings."
        return
      }
      let targets = vm.selectedAssets(in: displayedAssets).filter { $0.id != source.id }
      Task {
        do {
          _ = try library.store(source)
          let model = try await library.readModel(for: source)
          try Task.checkCancellation()
          guard batchLibrary?.id == library.id else { return }
          presentTransfer(
            source: .init(
              model: model, sourceName: source.displayName,
              scopeID: library.id, sourceAsset: source),
            assets: targets)
        } catch {
          clipboard.batchTransfers.error = error.localizedDescription
        }
      }
    }

    private func presentTransfer(source: AdjustmentClipboard.Contents, assets: [AssetRef]) {
      guard let clipboard else { return }
      do {
        guard let library = batchLibrary, source.scopeID == library.id else {
          throw BatchAdjustmentError.wrongLibrary
        }
        let targets = try assets.map { asset in
          _ = try library.store(asset)
          guard let target = asset.adjustmentTransferTarget else {
            throw BatchAdjustmentError.invalidOperation
          }
          return target
        }
        guard !targets.isEmpty else { return }
        adjustmentDraft = AdjustmentTransferDraft(
          source: source, targets: targets, library: library)
      } catch {
        clipboard.batchTransfers.error = error.localizedDescription
      }
    }
  }
#endif
