// MuiPresetsPanel.swift — Maple UI Organisms · Inspectors & panels
// (unified-component-catalog.md §4.3). The presets list (#1115): name and
// save the current edit, then a scrolling list of built-in and saved
// presets to apply or delete.
//
// Delete is two-step: the ✕ affordance flips the row into an inline
// "Delete?" confirm — no system alert.

import SwiftUI

public struct MuiPresetItem: Identifiable, Sendable {
  public let id: String
  public let name: String
  /// What the preset holds, such as "3 settings".
  public let summary: String

  public init(id: String, name: String, summary: String) {
    self.id = id
    self.name = name
    self.summary = summary
  }
}

public struct MuiPresetsPanel: View {
  let builtIn: [MuiPresetItem]
  let saved: [MuiPresetItem]
  /// The saved presets have not loaded yet.
  let isLoading: Bool
  @Binding var draftName: String
  let canSave: Bool
  let saveHint: String
  let errorText: String?
  let identifier: String
  let onSave: () -> Void
  let onApply: (String) -> Void
  let onDelete: (String) -> Void

  public init(
    builtIn: [MuiPresetItem], saved: [MuiPresetItem], isLoading: Bool = false,
    draftName: Binding<String>, canSave: Bool, saveHint: String, errorText: String? = nil,
    identifier: String = "presets-panel", onSave: @escaping () -> Void,
    onApply: @escaping (String) -> Void, onDelete: @escaping (String) -> Void
  ) {
    self.builtIn = builtIn
    self.saved = saved
    self.isLoading = isLoading
    self._draftName = draftName
    self.canSave = canSave
    self.saveHint = saveHint
    self.errorText = errorText
    self.identifier = identifier
    self.onSave = onSave
    self.onApply = onApply
    self.onDelete = onDelete
  }

  @State private var confirmingDeleteID: String?

  /// No generated token has these values (radius 6 and 8, spacing 8 and 16
  /// are the nearest).
  private static let fieldRadius: CGFloat = 7
  private static let fieldInset: CGFloat = 10
  private static let fieldVerticalInset: CGFloat = 7

  public var body: some View {
    VStack(alignment: .leading, spacing: Self.fieldInset) {
      Text("Presets")
        .font(MuiTokens.TypeScale.font(.sheetTitle))
        .foregroundStyle(MuiTokens.textMain)

      saveRow
      Text(saveHint)
        .font(MuiTokens.TypeScale.font(.body))
        .foregroundStyle(MuiTokens.textMuted)
        .accessibilityIdentifier("preset-save-hint")

      if let errorText {
        Text(errorText)
          .font(MuiTokens.TypeScale.font(.body))
          .foregroundStyle(MuiTokens.errorText)
          .accessibilityIdentifier("presets-error")
      }

      ScrollView {
        VStack(alignment: .leading, spacing: 6) {
          section("Built-in")
          ForEach(builtIn) { preset in
            presetRow(preset, deletable: false)
          }

          section("Saved")
          if isLoading {
            note("Loading…", identifier: "presets-loading")
          } else if saved.isEmpty {
            note("Nothing saved yet — name your current edit above.", identifier: "presets-empty")
          } else {
            ForEach(saved) { preset in
              presetRow(preset, deletable: true)
            }
          }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
      }
    }
    .padding(MuiTokens.spacingMd)
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .accessibilityIdentifier(identifier)
  }

  // MARK: - Save row

  private var saveRow: some View {
    HStack(spacing: MuiTokens.spacingSm) {
      TextField("Preset name", text: $draftName)
        .textFieldStyle(.plain)
        .font(MuiTokens.TypeScale.font(.rowLabel))
        .foregroundStyle(MuiTokens.textMain)
        .padding(.horizontal, Self.fieldInset)
        .padding(.vertical, Self.fieldVerticalInset)
        .background(MuiTokens.inputBg)
        .clipShape(RoundedRectangle(cornerRadius: Self.fieldRadius))
        .overlay(
          RoundedRectangle(cornerRadius: Self.fieldRadius)
            .stroke(MuiTokens.border, lineWidth: 0.5)
        )
        .onSubmit { if canSave { onSave() } }
        .accessibilityLabel("New preset name")
        .accessibilityIdentifier("preset-name-input")

      Button("Save") { onSave() }
        .buttonStyle(.plain)
        .font(MuiTokens.TypeScale.font(.chipLabel))
        .foregroundStyle(canSave ? MuiTokens.primary : MuiTokens.textMuted)
        .padding(.horizontal, 12)
        .padding(.vertical, Self.fieldVerticalInset)
        .background(MuiTokens.surfaceAlt)
        .clipShape(RoundedRectangle(cornerRadius: Self.fieldRadius))
        .disabled(!canSave)
        .accessibilityLabel("Save preset")
        .accessibilityIdentifier("preset-save")
    }
  }

  // MARK: - Rows

  private func section(_ title: String) -> some View {
    Text(title.uppercased())
      .font(MuiTokens.TypeScale.font(.eyebrow))
      .foregroundStyle(MuiTokens.textMuted)
      .padding(.top, MuiTokens.spacingSm)
  }

  private func note(_ text: String, identifier: String) -> some View {
    Text(text)
      .font(MuiTokens.TypeScale.font(.body))
      .foregroundStyle(MuiTokens.textMuted)
      .accessibilityIdentifier(identifier)
  }

  @ViewBuilder
  private func presetRow(_ preset: MuiPresetItem, deletable: Bool) -> some View {
    HStack(spacing: MuiTokens.spacingSm) {
      if confirmingDeleteID == preset.id {
        Text("Delete “\(preset.name)”?")
          .font(MuiTokens.TypeScale.font(.rowLabel))
          .foregroundStyle(MuiTokens.textMain)
        Spacer(minLength: MuiTokens.spacingXs)
        iconButton(
          systemName: "checkmark",
          label: "Confirm delete \(preset.name)",
          identifier: "preset-delete-confirm-\(preset.id)",
          tint: MuiTokens.errorText
        ) { onDelete(preset.id) }
        iconButton(
          systemName: "xmark",
          label: "Cancel delete",
          identifier: "preset-delete-cancel-\(preset.id)"
        ) { confirmingDeleteID = nil }
      } else {
        Button {
          onApply(preset.id)
        } label: {
          HStack {
            Text(preset.name)
              .font(MuiTokens.TypeScale.font(.rowLabel))
              .foregroundStyle(MuiTokens.textMain)
              .lineLimit(1)
            Spacer(minLength: MuiTokens.spacingXs)
            Text(preset.summary)
              .font(MuiTokens.TypeScale.font(.body))
              .foregroundStyle(MuiTokens.textMuted)
          }
          .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Apply preset \(preset.name)")
        .accessibilityIdentifier("preset-apply-\(preset.id)")

        if deletable {
          iconButton(
            systemName: "xmark",
            label: "Delete preset \(preset.name)",
            identifier: "preset-delete-\(preset.id)"
          ) { confirmingDeleteID = preset.id }
        }
      }
    }
    .padding(.horizontal, Self.fieldInset)
    .padding(.vertical, MuiTokens.spacingSm)
    .background(MuiTokens.surfaceAlt)
    .clipShape(RoundedRectangle(cornerRadius: MuiTokens.radiusMd))
  }

  private func iconButton(
    systemName: String,
    label: String,
    identifier: String,
    tint: Color = MuiTokens.textMuted,
    action: @escaping () -> Void
  ) -> some View {
    Button(action: action) {
      MuiIcon(name: systemName, size: .xs)
        .font(.system(size: 11, weight: .semibold))
        .foregroundStyle(tint)
        .frame(width: 24, height: 24)
        .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(label)
    .accessibilityIdentifier(identifier)
  }
}

#Preview("MuiPresetsPanel") {
  struct Demo: View {
    @State private var name = ""
    @State private var saved = [MuiPresetItem(id: "1", name: "Warm evening", summary: "3 settings")]

    var body: some View {
      MuiPresetsPanel(
        builtIn: [MuiPresetItem(id: "flat", name: "Flat", summary: "1 setting")],
        saved: saved, draftName: $name, canSave: !name.isEmpty,
        saveHint: "Saves 3 edited settings.", onSave: {}, onApply: { _ in },
        onDelete: { id in saved.removeAll { $0.id == id } })
    }
  }
  return Demo()
    .frame(width: 340, height: 420)
    .background(MuiTokens.surface)
}
