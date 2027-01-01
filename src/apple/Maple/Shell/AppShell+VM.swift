// AppShell+VM.swift — pure-function view-model helpers for AppShell.
//
// Pattern (issue #192): a SwiftUI view with non-trivial derivation gets a
// sibling `+VM.swift` whose contents are unit-testable in isolation
// (`AppShellVMTests` in the MapleTests target). To preserve that guarantee
// this file MUST NOT `import SwiftUI`. `AppShell.Mode` is a plain nested
// enum, so referencing it here needs nothing from SwiftUI.

import Foundation
import MapleCore

// MARK: - AppShellVM

/// Namespace for pure AppShell derivations. A caseless enum keeps the
/// helpers grouped without ever being instantiated. All members are static.
enum AppShellVM {

  // MARK: - Filmstrip landing surface (#3402)

  /// The pane-shell mode after a filmstrip tap while `mode` is on screen.
  ///
  /// A filmstrip belongs to the surface that hosts it, so tapping a
  /// sibling stays on that surface: the editor's rail keeps `.editing`
  /// (the user is mid-edit and wants the next photo in the same editor),
  /// Preview's rail keeps `.preview`. Neither routes through
  /// `AppShell.imageOpenMode` — that is the grid-tap / deep-link landing
  /// (`.preview`), and sending an editor-rail tap through it is exactly
  /// the bug #3402 fixes (every sibling pick silently dropped the user
  /// out of the editor).
  ///
  /// Off an image surface no filmstrip is mounted; a tap that still
  /// arrives (a callback firing after the surface was dismissed) lands
  /// where any other open would — Preview.
  ///
  /// A movie is the exception: see `editingMode(for:)`.
  static func filmstripLandingMode(
    hosting mode: AppShell.Mode, for asset: AssetRef
  ) -> AppShell.Mode {
    switch mode {
    case .editing: return editingMode(for: asset)
    case .browse, .preview, .panoramaMerge: return .preview
    }
  }

  /// Where a request to edit `asset` lands on the pane shell. The editor
  /// can't open a movie, so a movie gets Preview, which plays it.
  static func editingMode(for asset: AssetRef) -> AppShell.Mode {
    asset.isVideo ? .preview : .editing
  }

  // MARK: - Session bookkeeping

  /// The `EditSession` an in-place selection (deep link, document open,
  /// filmstrip sibling) edits against: the one the grid already primed
  /// (`AppShell.ensureSession(for:)` on cell appear) when present,
  /// then one a scrolled-past cell left in `buffer` (moved into `sessions`),
  /// otherwise a fresh one cached into `sessions` so the grid badges and
  /// a later editor open share the same instance. `created` tells the
  /// caller a sidecar load is still owed — kept out of here so the helper
  /// stays synchronous, with no side effect beyond the dictionary write.
  ///
  /// `remoteStore` is the caller's source-aware sidecar store resolver
  /// (`AppShell.remoteSidecarStore(for:)`), consulted only when a session is
  /// actually created. Without it a PhotoKit / SMB asset (no `primaryURL`)
  /// got a session with no store, so every edit on a filmstrip sibling was
  /// session-local (#4712).
  @MainActor
  static func ensureSession(
    for asset: AssetRef,
    in sessions: inout [AssetRef.ID: EditSession],
    adopting buffer: BrowseSessionBuffer<AssetRef.ID, EditSession>,
    remoteStore: () -> (any SidecarStoreProtocol)?
  ) -> (session: EditSession, created: Bool) {
    if let existing = sessions[asset.id] { return (existing, false) }
    if let staged = buffer.take(asset.id) {
      sessions[asset.id] = staged
      return (staged, false)
    }
    let session = makeSession(for: asset, remoteStore: remoteStore)
    sessions[asset.id] = session
    return (session, true)
  }

  @MainActor
  static func makeSession(
    for asset: AssetRef,
    remoteStore: () -> (any SidecarStoreProtocol)?
  ) -> EditSession {
    // FileProvider observer drives the progress on Files-app picks;
    // local files never call begin() and stay overlay-free.
    EditSession(
      asset: asset,
      remoteSidecarStore: remoteStore(),
      downloadProgress: DownloadProgress())
  }
}
