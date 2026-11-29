// AppShell+SourceRestore.swift — cold-start source selection, split out of
// AppShell+FolderActions.swift (#3773; the file-budget headroom gate,
// #2311, is why it moved).
//
// Contents:
//   • restoreLastSource — cold-start dispatch over SourceSelectionStore
//     (the decisions live in MapleCore's SourceRestore)
//   • autoPickInitialSource — cold-start fallback when no saved selection
//
// Same storage-sharing arrangement as the sibling `AppShell+*` extensions:
// these methods read/write `AppShell`'s internal `@State`.

import MapleCore
import SwiftUI

@MainActor
extension AppShell {
  // MARK: - Restore

  /// Returns once the restored source has finished loading, or after
  /// `SourceRestore.queuedOpenWait` if it has not, so the document / deep-link opens
  /// queued behind it are released onto a settled grid without waiting on a slow server.
  /// A load still running then is superseded by the first source the user picks.
  @MainActor
  func restoreLastSource() async {
    await SourceRestore.run(
      SourceRestoreActions(
        openFolder: { folderURL, bookmark in
          // Route through the same non-recursive folder-walk that
          // openSavedFolder uses — we want sub-folders + immediate images,
          // not a flattened descendant list. Hold scope for the whole
          // session so detached render tasks work.
          claimScope(for: folderURL)
          currentRootBookmark = bookmark
          browseVM.currentScopeRoot = folderURL
          await ThumbnailDiskCache.shared.configure(folderURL: folderURL)
          await RenderedPreviewCache.shared.configure(folderURL: folderURL)
          guard !Task.isCancelled else { return }
          librarySelection = .folder(path: folderURL.path)
          libraryTitle = folderURL.lastPathComponent
          await browseVM.loadFolder(url: folderURL)
          guard !Task.isCancelled else { return }
          pruneSessionsForNewAssetList()
        },
        connectSMB: { share in connectSavedSMB(share) },
        loadCloudLibrary: { serverID, folderID, libraryPath in
          loadCloudLibrary(serverID: serverID, folderID: folderID, libraryPath: libraryPath)
        },
        cloudLibraryHasFileAccess: { serverID in
          // Saved before the operator revoked file access (#2899)? The
          // browse grid would just 403. `sessionFor` restores from cache
          // without a network round-trip, so this check is cold-start-safe.
          let session = sessionFor(serverID)
          if !session.isSignedIn { await session.bootstrapAndRestore() }
          return session.hasFileAccess
        },
        openAllSourcesTimeline: { openAllSourcesTimeline() },
        autoPickInitialSource: { await autoPickInitialSource() }
      ),
      handle: restoreHandle)
  }

  /// Cold-start fallback when there's no saved selection. Picks the
  /// first sensible source so the user lands on something instead of
  /// staring at "Pick a folder in the sidebar." Priority:
  /// 1. First registered cloud server's first library
  /// 2. Most-recent local folder from SavedFolderStore that opens now (an
  ///    unplugged drive or a corrupt bookmark is skipped, and stays saved, #6257)
  /// 3. The cross-source Timeline, for a member no server lets browse files (#2899)
  /// 4. The Photos library
  ///
  /// PhotoKit sits last because a user who already has a cloud library or
  /// a saved folder has told us what they browse. It used to be excluded
  /// outright as "permission-gated and ambushy", but that hasn't been
  /// true since #2454 made selection and authorization separate steps:
  /// `loadPhotos` only reads `authorizationStatus()` (which never
  /// prompts) and hands an unauthorized library to the grid's permission
  /// panel. The system dialog still fires from exactly one place — that
  /// panel's Connect button.
  ///
  /// Landing here IS the point on a fresh install (#2924): with no cloud
  /// server and no saved folder, the alternative was an empty grid whose
  /// copy pointed at a sidebar the phone keeps behind a drawer.
  @MainActor
  func autoPickInitialSource() async {
    let cloud = await probeCloudForFallback()
    guard !Task.isCancelled else { return }
    // The order (cloud, a saved folder that opens, the Timeline for a restricted
    // member, Photos) is decided in MapleCore; this performs the choice.
    switch SourceRestore.launchFallbackChoice(
      firstCloudLibrary: cloud.library, sawRestrictedServer: cloud.sawRestrictedServer)
    {
    case .cloudLibrary(let serverID, let folderID, let libraryPath):
      await SourceRestore.finish(
        loadCloudLibrary(serverID: serverID, folderID: folderID, libraryPath: libraryPath))
    case .folder(let folder):
      await SourceRestore.finish(openSavedFolder(folder))
    case .timeline:
      await SourceRestore.finish(openAllSourcesTimeline())
    case .photos:
      await SourceRestore.finish(loadPhotos(filter: .all))
    }
  }

  /// The first registered cloud library the signed-in member can browse, and whether
  /// any server denied them file access (#2899): such a member has no browse surface
  /// anywhere, so once every other fallback is exhausted the cross-source Timeline
  /// is their home, matching the web app's restricted-member landing.
  @MainActor
  private func probeCloudForFallback() async -> CloudFallbackProbe {
    var sawRestrictedServer = false
    for serverURL in CloudServerRegistry.shared.servers {
      let session = sessionFor(serverURL)
      if !session.isSignedIn { await session.bootstrapAndRestore() }
      guard !Task.isCancelled else { break }
      guard session.isSignedIn else { continue }
      // Restricted on THIS server — keep checking the others; the
      // same account can be full-access on a different server.
      guard session.hasFileAccess else {
        sawRestrictedServer = true
        continue
      }
      let libs = await loadCloudFoldersFor(serverURL)
      guard !Task.isCancelled else { break }
      if let first = libs.first {
        return CloudFallbackProbe(
          library: (serverURL, first.id, first.path), sawRestrictedServer: sawRestrictedServer)
      }
    }
    return CloudFallbackProbe(library: nil, sawRestrictedServer: sawRestrictedServer)
  }
}

private struct CloudFallbackProbe {
  let library: (serverID: URL, folderID: String, libraryPath: String)?
  let sawRestrictedServer: Bool
}
