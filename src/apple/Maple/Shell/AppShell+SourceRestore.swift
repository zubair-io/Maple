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
  /// queued behind it are released onto a settled grid without waiting on a slow share.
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
        openHostSource: { kind, payload in restoreHostSource(kind: kind, payload: payload) },
        autoPickInitialSource: { await autoPickInitialSource() }
      ),
      handle: restoreHandle)
  }

  /// Cold-start fallback when there's no saved selection. Picks the
  /// first sensible source so the user lands on something instead of
  /// staring at "Pick a folder in the sidebar." Priority:
  /// 1. Most-recent local folder from SavedFolderStore that opens now (an
  ///    unplugged drive or a corrupt bookmark is skipped, and stays saved, #6257)
  /// 2. The Photos library
  ///
  /// PhotoKit sits last because a user who already has a saved folder has
  /// told us what they browse. It used to be excluded outright as
  /// "permission-gated and ambushy", but that hasn't been true since #2454
  /// made selection and authorization separate steps: `loadPhotos` only
  /// reads `authorizationStatus()` (which never prompts) and hands an
  /// unauthorized library to the grid's permission panel. The system dialog
  /// still fires from exactly one place — that panel's Connect button.
  ///
  /// Landing here IS the point on a fresh install (#2924): with no saved
  /// folder, the alternative was an empty grid whose copy pointed at a
  /// sidebar the phone keeps behind a drawer.
  @MainActor
  func autoPickInitialSource() async {
    // The order (a saved folder that opens, then Photos) is decided in MapleCore;
    // this performs the choice.
    switch SourceRestore.launchFallbackChoice() {
    case .folder(let folder):
      await SourceRestore.finish(openSavedFolder(folder))
    case .photos:
      await SourceRestore.finish(loadPhotos(filter: .all))
    }
  }
}
