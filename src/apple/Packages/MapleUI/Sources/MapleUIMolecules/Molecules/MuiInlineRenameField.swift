// MuiInlineRenameField.swift — Maple UI Molecules-L1
// (unified-component-catalog.md §2.1). The edit-mode field of an inline
// rename (#2638, #2842).
//
// A host owns its own static-label chrome — where the name sits, what it
// looks like, how editing begins — and mounts this ONE view while editing,
// so the rename mechanics (draft seeding, focus, submit, extension-change
// warning, error surfacing) exist exactly once. It has no file-op logic:
// the caller commits and cancels through the two closures.
//
// `idPrefix` namespaces accessibility identifiers per host so each surface
// keeps its own stable IDs without forking the field's structure.

import SwiftUI

public struct MuiInlineRenameField: View {
  /// What a submitted draft does.
  public enum Submission: Equatable {
    /// Blank after trimming: stay in the field.
    case ignore
    /// Unchanged: leave edit mode.
    case cancel
    /// A different extension: ask before committing.
    case confirmExtensionChange(String)
    case commit(String)
  }

  let filename: String
  let font: Font
  let idPrefix: String
  /// Why the last commit failed, shown under the field.
  let errorText: String?
  let autofocus: Bool
  let changesExtension: (_ original: String, _ proposed: String) -> Bool
  let onCommit: (String) -> Void
  let onCancel: () -> Void

  /// Draft text for the edit field. Seeded from the full filename on
  /// appear — a host mounts the field only while editing, so this always
  /// runs exactly once per edit session.
  @State private var draft: String = ""
  @FocusState private var fieldFocused: Bool
  /// Non-nil while a submitted filename changes the extension and is
  /// awaiting a second confirm/cancel before it's actually committed.
  @State private var pendingExtensionChange: String?

  public init(
    filename: String,
    font: Font = MuiTokens.TypeScale.font(.filename),
    idPrefix: String = "rename-field",
    errorText: String? = nil,
    autofocus: Bool = true,
    changesExtension: @escaping (_ original: String, _ proposed: String) -> Bool = { _, _ in false },
    onCommit: @escaping (String) -> Void,
    onCancel: @escaping () -> Void
  ) {
    self.filename = filename
    self.font = font
    self.idPrefix = idPrefix
    self.errorText = errorText
    self.autofocus = autofocus
    self.changesExtension = changesExtension
    self.onCommit = onCommit
    self.onCancel = onCancel
  }

  public static func submission(
    original: String, draft: String, changesExtension: (String, String) -> Bool
  ) -> Submission {
    let trimmed = draft.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty else { return .ignore }
    guard trimmed != original else { return .cancel }
    return changesExtension(original, trimmed) ? .confirmExtensionChange(trimmed) : .commit(trimmed)
  }

  public var body: some View {
    VStack(alignment: .leading, spacing: Self.rowSpacing) {
      TextField("Filename", text: $draft)
        .textFieldStyle(.plain)
        .font(font)
        .foregroundStyle(MuiTokens.textMain)
        .padding(.horizontal, MuiTokens.spacingSm)
        .padding(.vertical, MuiTokens.spacingXs)
        .background(MuiTokens.inputBg, in: RoundedRectangle(cornerRadius: MuiTokens.radiusXs))
        .overlay(RoundedRectangle(cornerRadius: MuiTokens.radiusXs).stroke(MuiTokens.borderHi, lineWidth: 1))
        .focused($fieldFocused)
        .onSubmit(submitDraft)
        .onKeyPress(.escape) {
          onCancel()
          return .handled
        }
        .accessibilityIdentifier("\(idPrefix)-field")
        .accessibilityLabel("Filename")
      if let error = errorText {
        Text(error)
          .font(MuiTokens.TypeScale.font(.body))
          .foregroundStyle(MuiTokens.errorText)
          .accessibilityIdentifier("\(idPrefix)-error")
      }
      if let pendingExtensionChange {
        extensionWarning(newFilename: pendingExtensionChange)
      }
    }
    .onAppear {
      draft = filename
      guard autofocus else { return }
      // Defer focus by one runloop pass so SwiftUI mounts the field before
      // the focus binding claims it.
      DispatchQueue.main.async { fieldFocused = true }
    }
  }

  /// Between the field, the error line and the warning. No generated spacing
  /// token has this value (4 and 8 are the nearest).
  private static let rowSpacing: CGFloat = 6

  private func submitDraft() {
    switch Self.submission(original: filename, draft: draft, changesExtension: changesExtension) {
    case .ignore: return
    case .cancel: onCancel()
    case .confirmExtensionChange(let proposed): pendingExtensionChange = proposed
    case .commit(let proposed): onCommit(proposed)
    }
  }

  // MARK: - Extension-change warning

  private func extensionWarning(newFilename: String) -> some View {
    VStack(alignment: .leading, spacing: Self.rowSpacing) {
      Text("Changing the file extension doesn't convert the file — it stays the same format.")
        .font(MuiTokens.TypeScale.font(.body))
        .foregroundStyle(MuiTokens.textMuted)
      HStack(spacing: MuiTokens.spacingSm) {
        Button("Cancel") { pendingExtensionChange = nil }
          .buttonStyle(.plain)
          .foregroundStyle(MuiTokens.textMuted)
          .accessibilityIdentifier("\(idPrefix)-extension-cancel")
        Button("Rename Anyway") {
          pendingExtensionChange = nil
          onCommit(newFilename)
        }
        .buttonStyle(.plain)
        .foregroundStyle(MuiTokens.primary)
        .accessibilityIdentifier("\(idPrefix)-extension-confirm")
      }
    }
    .accessibilityElement(children: .contain)
    .accessibilityIdentifier("\(idPrefix)-extension-warning")
  }
}

// MARK: - Previews

#Preview("MuiInlineRenameField") {
  MuiInlineRenameField(
    filename: "IMG_0001.dng", idPrefix: "preview-filename", onCommit: { _ in }, onCancel: {}
  )
  .padding()
  .background(MuiTokens.bg)
}
