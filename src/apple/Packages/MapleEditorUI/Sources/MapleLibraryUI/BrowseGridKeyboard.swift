// BrowseGridKeyboard.swift — the grid's error banner and keyboard shortcuts

import MapleCanvasUI
import MapleLibrary
import MapleTheme
import MapleUI
import SwiftUI
import os

#if os(macOS)
  import AppKit
#endif

// MARK: - ErrorBanner

/// Thin red banner that sits at the top of the grid when `vm.loadError`
/// is non-nil. Matches the shape of the web `app-error-banner`.
struct ErrorBanner: View {
  let message: String
  let onRetry: () -> Void
  let onDismiss: () -> Void

  var body: some View {
    HStack(spacing: 8) {
      MuiIcon(name: "warning", size: .sm, filled: true)
        .foregroundStyle(MapleTokens.errorText)
      Text(message)
        .font(.system(size: 11))
        .foregroundStyle(MapleTokens.errorText)
        .lineLimit(2)
      Spacer()
      Button("Retry", action: onRetry)
        .font(.system(size: 11))
        .buttonStyle(.plain)
        .foregroundStyle(MapleTokens.primary)
      Button {
        onDismiss()
      } label: {
        MuiIcon(name: "close", size: .xs)
          .font(.system(size: 10, weight: .semibold))
          .foregroundStyle(MapleTokens.textMuted)
      }
      .buttonStyle(.plain)
      .accessibilityLabel("Dismiss error")
      .accessibilityIdentifier("browse-error-dismiss")
    }
    .padding(10)
    .background(
      RoundedRectangle(cornerRadius: MapleTokens.Radius.sm)
        .fill(MapleTokens.errorBg)
        .overlay(
          RoundedRectangle(cornerRadius: MapleTokens.Radius.sm)
            .stroke(MapleTokens.errorText.opacity(0.4), lineWidth: 0.5)
        )
    )
  }
}

// MARK: - Keyboard shortcuts via ViewModifier

struct BrowseKeyboardShortcuts: ViewModifier {
  let vm: BrowseViewModel
  @Binding var sessions: [AssetRef.ID: EditSession]
  let sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>
  let visibleAssets: [AssetRef]
  /// #944: ⌘C copies the focused image's adjustments; ⌘V pastes the
  /// clipboard's adjustments onto every checked asset. `nil` leaves the
  /// shortcut unclaimed (no clipboard wired — e.g. previews).
  var onCopyAdjustments: (() -> Void)? = nil
  var onPasteAdjustments: (() -> Void)? = nil
  /// The List's rows run down the page, so up and down move as well.
  var movesByRow = false
  /// The justified grid moves up and down to the nearest photo on the next
  /// line.
  var movesByLine = false
  /// Opens the selected photo; in the List, Return opens, as it does in
  /// the Mac grid.
  var onOpenSelected: (() -> Void)? = nil

  /// #2638 — Enter on a selected (non-editing, non-multi-select) asset
  /// begins inline rename. Reads the environment action directly rather
  /// than threading a callback param through `BrowseGrid`'s init — the
  /// grid has no other reason to know about rename.
  @Environment(\.assetRename) private var assetRename

  /// A name or a filter being typed keeps its letters, digits and Return.
  private var takesKeys: Bool { assetRename?.renamingAssetID == nil && !vm.isTypingFilter }

  func body(content: Content) -> some View {
    content
      // Arrow navigation
      .onKeyPress(.rightArrow) { selectNext() }
      .onKeyPress(.leftArrow) { selectPrev() }
      .onKeyPress(.downArrow) { moveDown() }
      .onKeyPress(.upArrow) { moveUp() }
      // #2638: inline rename entry point. Single-select only — Enter
      // during multi-select has no one obvious target and multi-asset
      // rename isn't this ticket's scope (batch rename is #2639).
      // `.ignored` when there's nothing to act on so this doesn't
      // swallow Enter for some other in-focus control.
      .onKeyPress(.return) { pressReturn() }
      // Star ratings 1-5
      .onKeyPress("1") {
        guard takesKeys else { return .ignored }
        setStars(1)
        return .handled
      }
      .onKeyPress("2") {
        guard takesKeys else { return .ignored }
        setStars(2)
        return .handled
      }
      .onKeyPress("3") {
        guard takesKeys else { return .ignored }
        setStars(3)
        return .handled
      }
      .onKeyPress("4") {
        guard takesKeys else { return .ignored }
        setStars(4)
        return .handled
      }
      .onKeyPress("5") {
        guard takesKeys else { return .ignored }
        setStars(5)
        return .handled
      }
      .onKeyPress("0") {
        guard takesKeys else { return .ignored }
        setStars(0)
        return .handled
      }
      // Pick / reject
      .onKeyPress("p") {
        guard takesKeys else { return .ignored }
        setFlag(.pick)
        return .handled
      }
      .onKeyPress("x") {
        guard takesKeys else { return .ignored }
        setFlag(.reject)
        return .handled
      }
      .onKeyPress("u") {
        guard takesKeys else { return .ignored }
        setFlag(.none)
        return .handled
      }
      // #944: copy/paste adjustments — Command-modified, so these use
      // the `KeyPress`-carrying overload to inspect `.modifiers`
      // rather than the bare-key overload the shortcuts above use.
      .onKeyPress("c", phases: .down) { press in
        guard takesKeys else { return .ignored }
        guard press.modifiers.contains(.command), let onCopyAdjustments else { return .ignored }
        onCopyAdjustments()
        return .handled
      }
      .onKeyPress("v", phases: .down) { press in
        guard takesKeys else { return .ignored }
        guard press.modifiers.contains(.command), let onPasteAdjustments else { return .ignored }
        onPasteAdjustments()
        return .handled
      }
      #if os(iOS)
        .background {
          BrowseGridKeys(keys: takesKeys ? hardwareKeys : [], selectedID: vm.selectedID)
        }
      #endif
  }

  #if os(iOS)
    private var hardwareKeys: [BrowseGridKeys.Key] {
      var keys: [BrowseGridKeys.Key] = [
        .init(input: UIKeyCommand.inputRightArrow) { _ = selectNext() },
        .init(input: UIKeyCommand.inputLeftArrow) { _ = selectPrev() },
        .init(input: UIKeyCommand.inputDownArrow) { _ = moveDown() },
        .init(input: UIKeyCommand.inputUpArrow) { _ = moveUp() },
        .init(input: "\r") { _ = pressReturn() },
        .init(input: "p") { setFlag(.pick) },
        .init(input: "x") { setFlag(.reject) },
        .init(input: "u") { setFlag(.none) },
      ]
      keys += (0...5).map { stars in .init(input: "\(stars)") { setStars(stars) } }
      if let onCopyAdjustments {
        keys.append(.init(input: "c", modifiers: .command, action: onCopyAdjustments))
      }
      if let onPasteAdjustments {
        keys.append(.init(input: "v", modifiers: .command, action: onPasteAdjustments))
      }
      return keys
    }
  #endif

  private func selectNext() -> KeyPress.Result {
    guard takesKeys else { return .ignored }
    vm.selectNext(in: visibleAssets)
    return .handled
  }

  private func selectPrev() -> KeyPress.Result {
    guard takesKeys else { return .ignored }
    vm.selectPrev(in: visibleAssets)
    return .handled
  }

  private func moveDown() -> KeyPress.Result {
    guard takesKeys else { return .ignored }
    if movesByLine, vm.selectOnNextLine(forward: true, in: visibleAssets) { return .handled }
    guard movesByRow else { return .ignored }
    vm.selectNext(in: visibleAssets)
    return .handled
  }

  private func moveUp() -> KeyPress.Result {
    guard takesKeys else { return .ignored }
    if movesByLine, vm.selectOnNextLine(forward: false, in: visibleAssets) { return .handled }
    guard movesByRow else { return .ignored }
    vm.selectPrev(in: visibleAssets)
    return .handled
  }

  private func pressReturn() -> KeyPress.Result {
    guard takesKeys else { return .ignored }
    if movesByRow, let onOpenSelected, !vm.isSelecting, vm.selectedID != nil {
      onOpenSelected()
      return .handled
    }
    guard !vm.isSelecting,
      let asset = visibleAssets.first(where: { $0.id == vm.selectedID }),
      let assetRename
    else { return .ignored }
    assetRename.begin(asset)
    return .handled
  }

  private func setStars(_ n: Int) {
    updateCulling { $0.stars = n }
  }

  private func setFlag(_ f: CullFlag) {
    updateCulling { $0.flag = f }
  }

  /// A primed session may not have loaded its sidecar yet; `setCulling`
  /// waits for it so a rating never rewrites saved edits as defaults (#4708).
  private func updateCulling(_ edit: @escaping (inout CullingState) -> Void) {
    guard let id = vm.selectedID,
      visibleAssets.contains(where: { $0.id == id }),
      let session = sessionBuffer.adopt(id, into: &sessions)
    else { return }
    Task { @MainActor in
      guard vm.selectedVisibleAsset(sessions: sessions)?.id == id else { return }
      do {
        try await session.setCulling(edit)
      } catch {
        browseGridLogger.error(
          "rating not saved — sidecar unreadable: \(error.localizedDescription, privacy: .public)")
      }
    }
  }
}

extension View {
  func keyboardShortcuts(
    vm: BrowseViewModel,
    sessions: Binding<[AssetRef.ID: EditSession]>,
    sessionBuffer: BrowseSessionBuffer<AssetRef.ID, EditSession>,
    visibleAssets: [AssetRef],
    onCopyAdjustments: (() -> Void)? = nil,
    onPasteAdjustments: (() -> Void)? = nil,
    movesByRow: Bool = false,
    movesByLine: Bool = false,
    onOpenSelected: (() -> Void)? = nil
  ) -> some View {
    modifier(
      BrowseKeyboardShortcuts(
        vm: vm,
        sessions: sessions,
        sessionBuffer: sessionBuffer,
        visibleAssets: visibleAssets,
        onCopyAdjustments: onCopyAdjustments,
        onPasteAdjustments: onPasteAdjustments,
        movesByRow: movesByRow,
        movesByLine: movesByLine,
        onOpenSelected: onOpenSelected
      ))
  }
}
