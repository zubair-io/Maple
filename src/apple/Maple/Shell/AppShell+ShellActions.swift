// AppShell+ShellActions.swift — deep-link helpers, toolbar, settings navigation and the batch metadata and rename actions.

import MapleCore
import MapleLibraryUI
import MapleTheme
import OSLog
import SwiftUI

#if os(iOS)
  import UIKit
#endif

extension AppShell {
  // MARK: - Deep-link helpers

  /// Reset every transient piece of UI (sheets + iPhone drawer)
  /// so a deep-link destination renders cleanly. Lives here, not
  /// in `AppShell+DeepLink.swift`, because several of the state
  /// vars below (`settingsRequest`, `isDrawerOpen`) are
  /// `private` to this file — keeping the helper internal-but-
  /// file-local lets the extension delegate without widening their
  /// access. Per spec §2 warm-launch behavior.
  @MainActor
  func dismissAllTransientUI() {
    showSMBSheet = false
    settingsRequest = nil
    #if os(iOS)
      isDrawerOpen = false
    #endif
  }

  // MARK: - Toolbar

  /// Wires `AppShell` state into `AppShellToolbar` (defined in
  /// `AppShellToolbar.swift`). Kept as a small computed property so each
  /// call site can write `.toolbar { browseToolbarContent }` without
  /// repeating the parameter list.
  /// True on the iPhone tab-bar shell, where Library / Settings
  /// live in the bottom tab bar (so the toolbar omits them). Mirrors the
  /// `MapleShellKind.current` check in `body`. Always false on macOS.
  private var isCompactShell: Bool {
    #if os(iOS)
      return MapleShellKind.current == .phoneTab
    #else
      return false
    #endif
  }

  /// The Mac Browse title row carries Select, View and Settings (#6699).
  private var browseTitleRowOwnsControls: Bool {
    #if os(macOS)
      true
    #else
      false
    #endif
  }

  @ToolbarContentBuilder
  var browseToolbarContent: some ToolbarContent {
    AppShellToolbar(
      // `.editing` and `.preview` both own their chrome (back chevron,
      // export/share, filename), so the window toolbar suppresses every
      // browse control (fill/fit, select) and Settings (#815, #4326; Fast
      // Preview §1). Both surfaces also hide the toolbar itself on Mac/iPad
      // to run the photo to the top edge (#5435).
      isEditing: mode == .editing || mode == .preview || browseTitleRowOwnsControls,
      isCompact: isCompactShell,
      browseDisplayMode: $browseDisplayMode,
      onSettings: { showAppSettings() },
      // M1 multi-select (#1236): show the Select/Done toggle in browse mode only.
      isSelecting: browseVM.isSelecting,
      onToggleSelect: mode == .browse
        ? {
          if browseVM.isSelecting {
            browseVM.exitSelectMode()
          } else {
            browseVM.enterSelectMode()
          }
        } : nil
    )
  }

  // MARK: - Settings navigation

  func showAppSettings(initialTab: SettingsTab? = nil) {
    #if os(macOS)
      if let initialTab {
        SettingsNavigation.shared.selectedTab = initialTab
      }
      openSettings()
    #else
      settingsRequest = SettingsRequest(tab: initialTab)
    #endif
  }

  // MARK: - Batch metadata actions (M4, #1629)

  /// Open the batch metadata editor with the currently-selected assets.
  func openBatchMetadata() {
    // The view model writes through live sessions and edits the file directly
    // for photos without one; a staged session missed here would keep its
    // old rating and write it back on the photo's next edit.
    browseSessionBuffer.flush(into: &sessions)
    let assets = browseVM.selectedAssets(sessions: sessions)
    guard !assets.isEmpty else { return }
    // Snapshot the selection + sessions once, at open time. Presenting via
    // .sheet(item:) keeps this instance alive for the sheet's lifetime.
    batchMetadataVM = BatchMetadataViewModel(
      assets: assets,
      sessions: sessions
    )
  }

  // MARK: - Batch rename actions (#2641)

  /// Open the batch rename sheet with the currently-selected assets.
  /// Snapshots the selection once, at open time — same reasoning as
  /// `openBatchMetadata`. Routing (Filesystem/SMB/unsupported) is
  /// decided once for the whole selection here, then baked into the
  /// `BatchRenameViewModel` the sheet is handed.
  func openBatchRename() {
    let assets = browseVM.selectedAssets(sessions: sessions)
    guard !assets.isEmpty else { return }
    switch batchRenameRouting(for: assets) {
    case .unsupported(let reason):
      batchRenameVM = BatchRenameViewModel(assets: assets, routing: .unsupported(reason))
    case .filesystem:
      batchRenameVM = BatchRenameViewModel(assets: assets, routing: .filesystem)
    case .smb:
      guard let source = browseVM.currentSource as? SMBSource else {
        batchRenameVM = BatchRenameViewModel(
          assets: assets, routing: .unsupported("SMB share is not connected."))
        return
      }
      batchRenameVM = BatchRenameViewModel(assets: assets, routing: .smb, smbSource: source)
    case .source:
      batchRenameVM = BatchRenameViewModel(
        assets: assets, renamingThrough: browseVM.currentSource)
    }
  }
}
