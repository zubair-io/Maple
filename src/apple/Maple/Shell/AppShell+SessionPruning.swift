// AppShell+SessionPruning.swift — which edit sessions stay resident as the editor opens and the asset list changes.

import MapleCore
import MapleLibraryUI
import MapleTheme
import OSLog
import SwiftUI

#if os(iOS)
  import UIKit
#endif

extension AppShell {
  /// Core "prune to a keep-set" primitive — both `pruneInactiveSessions`
  /// (editor-open) and `pruneSessionsForNewAssetList` (folder/library
  /// navigation) reduce their intent to "these asset ids must stay
  /// resident" and call this to do the actual eviction, rather than each
  /// reimplementing the dictionary filter. The guard avoids a spurious
  /// `@State` rewrite (and shell re-render) when nothing would actually
  /// be dropped. The real teardown work — cancelling the evicted
  /// `EditSession`'s outstanding tasks — happens in `EditSession.deinit`
  /// once the reassignment below drops the last strong reference; see
  /// `prunedSessions(_:keeping:)` in MapleCore.
  @MainActor
  private func pruneSessions(keeping keepIDs: Set<AssetRef.ID>) {
    browseSessionBuffer.removeAll(keeping: keepIDs)
    guard sessions.keys.contains(where: { !keepIDs.contains($0) }) else { return }
    sessions = prunedSessions(sessions, keeping: keepIDs)
  }

  /// Pane-shell (iPad/Mac) memory guard: keep only the active editor's session
  /// resident. Each EditSession holds GPU live buffers + a decoded cache —
  /// roughly one large RAW's worth — and the `open*` actions cache every opened
  /// asset in `sessions` without ever pruning, so switching between two 100 MP
  /// RAWs held both resident and jetsam-killed iOS at the per-process limit
  /// (#1660). Called when an editor opens and when the active asset changes;
  /// no-op while browsing (so the folder pre-create priming survives the grid).
  /// The iPhone shell prunes in `EditorDestination` — this is its pane-shell +
  /// filmstrip equivalent.
  @MainActor
  func pruneInactiveSessions() {
    guard isImageOpen, let id = browseVM.selectedID else { return }
    // Whether or not `id` is resident yet, the only id allowed to survive
    // is the active one — `pruneSessions` reduces to `sessions = [:]` when
    // it isn't resident (mirrors EditorDestination's own `sessions = [:]`,
    // #1661 review) and to "drop every other entry" when it is.
    pruneSessions(keeping: [id])
  }

  /// Pane-shell + iPhone memory guard: prune `sessions` whenever a folder /
  /// library navigation replaces the visible asset list. `loadFolder`
  /// pre-creates a session for every asset in the folder it loads, and
  /// `primeVisibleCellSession(for:)` primes one for every grid cell scrolled
  /// into view — neither ever prunes, so re-browsing the same folder, or
  /// navigating to a different one, only ever added entries, growing
  /// memory without bound while pure browsing (#2038). Keeps every asset
  /// in the NEW current list (so a still-visible cell's prime on next
  /// appear is a no-op, not a re-create) plus the actively-
  /// open editor asset, if any (mirrors `pruneInactiveSessions`'s
  /// `isImageOpen` guard — never evict the session the user is looking
  /// at mid-navigation, e.g. a filmstrip-driven folder change).
  @MainActor
  func pruneSessionsForNewAssetList() {
    let currentIDs = Set(browseVM.assets.map(\.id))
    let openID = isImageOpen ? browseVM.selectedID : nil
    let keepIDs = openID.map { currentIDs.union([$0]) } ?? currentIDs
    pruneSessions(keeping: keepIDs)
  }

  /// System memory-pressure response (#2037): free every INACTIVE
  /// session's decoded-image cache, deep-zoom tile cache, and GPU-live
  /// session — reusing `pruneInactiveSessions()`'s "active = the current
  /// `browseVM.selectedID`" signal. Unlike `pruneInactiveSessions()` (which
  /// evicts the whole `EditSession` and only runs on an open/switch), this
  /// keeps every session resident (so browsing back to one is instant) and
  /// only drops its re-derivable transient buffers — the active session is
  /// never touched, so the current edit doesn't stall.
  @MainActor
  func releaseTransientMemoryForInactiveSessions() {
    let activeID = browseVM.selectedID
    for (id, session) in sessions where id != activeID {
      Task { await session.releaseTransientMemory() }
    }
  }

  /// iOS backgrounding response (#2037): backgrounded apps are jetsam's
  /// first victims, so free every session's transient buffers — including
  /// the active one's GPU-live session and decoded cache. Both self-heal
  /// on foreground: the GPU driver reopens via the existing `!isOpen`
  /// guard (`presentViaGpuLive`), and the decoded-image cache repopulates
  /// via the ordinary cache-miss decode path.
  ///
  /// `excluding` is the currently-editing session's id, when
  /// `persistPreviewOnBackground` is about to run one for it: that persist
  /// reads the live GPU frame (`refreshThumbnailFromCurrentGpuFrame`), so
  /// releasing it concurrently here would race `closeSession()` against
  /// that readback on the same `GpuLiveDriver`. That session releases
  /// itself from within the persist's own completion instead (see the
  /// `scenePhase` observer below), sequenced safely after the readback.
  @MainActor
  func releaseTransientMemoryForAllSessions(excluding: AssetRef.ID? = nil) {
    for (id, session) in sessions where id != excluding {
      Task { await session.releaseTransientMemory() }
    }
  }
}
