// EditorPresets.swift — the presets list bound to the edit and the preset
// store (#1115, spec §10.7). The panel itself is Maple UI's.
//
// Shared content for both presentations of the presets pill: projected
// into the S1c bottom sheet on iPhone/iPad (`mapleBottomSheet`) and into
// a popover on macOS — see EditorView. Lists built-ins (read-only) and
// user presets; applying routes through `EditorState.applyPreset`
// (sparse merge → ONE undo entry → existing debounced sidecar save).

import MapleRender
import MapleUI
import SwiftUI

public struct EditorPresets: View {
  @Bindable var state: EditorState
  let store: PresetStore
  var onApplied: () -> Void = {}

  public init(state: EditorState, store: PresetStore, onApplied: @escaping () -> Void = {}) {
    self.state = state
    self.store = store
    self.onApplied = onApplied
  }

  @State private var userPresets: [Preset] = []
  @State private var loaded = false
  @State private var draftName = ""
  @State private var errorText: String?

  /// Sparse capture of the current edit state — what "Save" would store.
  private var capturedFields: [String: PresetFieldValue] {
    state.capturePresetFields()
  }

  private var canSave: Bool {
    !capturedFields.isEmpty
      && Preset.normalizeName(draftName) != nil
  }

  private var saveHint: String {
    let count = capturedFields.count
    return count == 0
      ? "No edited settings to save — adjust something first."
      : "Saves \(count) edited setting\(count == 1 ? "" : "s")."
  }

  private func item(_ preset: Preset) -> MuiPresetItem {
    MuiPresetItem(id: preset.id, name: preset.name, summary: fieldSummary(preset))
  }

  private func preset(_ id: String) -> Preset? {
    (PresetStore.builtins + userPresets).first { $0.id == id }
  }

  public var body: some View {
    MuiPresetsPanel(
      builtIn: PresetStore.builtins.map(item),
      saved: userPresets.map(item),
      isLoading: !loaded,
      draftName: $draftName,
      canSave: canSave,
      saveHint: saveHint,
      errorText: errorText,
      identifier: "editor-presets-panel",
      onSave: save,
      onApply: { id in
        if let preset = preset(id) { apply(preset) }
      },
      onDelete: { id in
        if let preset = preset(id) { confirmDelete(preset) }
      }
    )
    .task { await load() }
  }

  private func fieldSummary(_ preset: Preset) -> String {
    let n = preset.fields.count
    return n == 1 ? "1 setting" : "\(n) settings"
  }

  // MARK: - Actions

  private func load() async {
    do {
      userPresets = try await store.list()
    } catch {
      errorText = error.localizedDescription
    }
    loaded = true
  }

  private func apply(_ preset: Preset) {
    if state.applyPreset(preset) {
      onApplied()
    } else {
      errorText = "“\(preset.name)” has no settings this version can apply."
    }
  }

  private func save() {
    let name = draftName
    let fields = capturedFields
    Task {
      do {
        let created = try await store.save(name: name, fields: fields)
        userPresets = try await store.list()
        draftName = ""
        errorText = nil
        _ = created
      } catch {
        errorText = error.localizedDescription
      }
    }
  }

  private func confirmDelete(_ preset: Preset) {
    Task {
      do {
        try await store.delete(id: preset.id)
        userPresets.removeAll { $0.id == preset.id }
        errorText = nil
      } catch {
        errorText = error.localizedDescription
      }
    }
  }
}

#if DEBUG
  #Preview("EditorPresets") {
    let state = EditorState(session: EditSession.preview())
    return EditorPresets(
      state: state,
      store: PresetStore(
        directory: FileManager.default.temporaryDirectory
          .appendingPathComponent("maple-presets-preview")
      )
    )
    .frame(width: 340, height: 480)
    .background(MuiTokens.surface)
  }
#endif
