// AppShell+DocumentOpen.swift — consume `DocumentOpenRouter.shared` and open
// the document in the editor.
//
// Mirrors AppShell+DeepLink: consumed from `AppShell.body` in two places —
//   • `.task` (cold start), after `restoreLastSource()`, so an opened document
//     wins over the restored grid; and
//   • `.onChange(of: DocumentOpenRouter.shared.pendingFileURL)` (warm launch),
//     when the user opens a file while the app is already foregrounded.
//
// The opened URL carries a LaunchServices security-scope grant on the FILE
// (claimed + held by `DocumentOpenRouter`), so we build the single-asset
// `AssetRef` with `scopeParentURL` set to the file URL itself — that is the URL
// the sandboxed FFI read claims scope on, which is what lets a sandboxed open
// of a RAW outside the container actually decode instead of going black (#1589).

import MapleCore
import OSLog
import SwiftUI

private let docOpenShellLog = Logger(subsystem: "app.justmaple.aperture", category: "document-open")

extension AppShell {
  /// Pulls `DocumentOpenRouter.shared.consume()` and opens the file in the
  /// editor. No-op when nothing is queued — idempotent, so calling it again
  /// without a new open is a fast nil-check.
  @MainActor
  func consumePendingOpenedDocument() {
    guard
      let url = DocumentOpenRouter.shared.consume(
        afterSourceRestore: hasRestoredInitialSource
      )
    else { return }
    // A restore that outran its wait must not publish over the file the user opened.
    restoreHandle.supersede()
    // Scope the read claim on the opened file URL itself (LaunchServices
    // grants security scope on the file, not its parent directory).
    browseVM.loadSingleAsset(url: url, scopeParentURL: url)
    guard let asset = browseVM.assets.first else {
      docOpenShellLog.error(
        "document open \(url.lastPathComponent, privacy: .private) — no asset after load")
      return
    }
    docOpenShellLog.notice(
      "document open \(url.lastPathComponent, privacy: .private) — opening editor")
    #if os(iOS)
      isDrawerOpen = false
    #endif
    nameGrid(after: url)
    openEditor(for: asset)
  }

  /// The grid behind an opened file holds only that photo, so on the Mac and
  /// iPad it stops naming the folder that was there before.
  private func nameGrid(after url: URL) {
    #if os(iOS)
      guard MapleShellKind.current != .phoneTab else { return }
    #endif
    librarySelection = .none
    libraryTitle = url.lastPathComponent
  }
}
