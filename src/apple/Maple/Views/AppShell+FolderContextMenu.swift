// AppShell+FolderContextMenu.swift — New Folder / Rename / Move to Trash
// action methods behind the source-tree right-click context menu (#2645).
//
// Wires the sidebar's local (`FolderTreeRow`) and SMB (`SMBFolderTreeRow`)
// context-menu actions to the `MapleCore` folder-CRUD engines
// (`LocalFileOperations+Folders`, `+Trash`, `SMBFileOperations+Folders`,
// `+Listing`). This file is UI wiring only — every actual filesystem or
// network operation lives in `MapleCore`.
//
// SMB folder Rename/Trash (#2697) — `SMBSource.renameFolder`/`trashFolder`
// (throwaway-connection statics, mirroring the pre-existing
// `createFolderAtShareRoot`) route `SMBFolderTreeRow`'s subfolder-row
// context-menu items to `SMBFileOperations+Folders`'s `renameFolder`/
// `deleteFolder`. Reachable on any saved share, not only the currently
// open one — same reasoning `createSMBFolder` below already documents.

import MapleCore
import SwiftUI

@MainActor
extension AppShell {

  // MARK: - Local Filesystem

  /// Create `name` inside `parentURL`. `rootBookmark` is the nearest saved
  /// ancestor's security-scope bookmark (same value `FolderTreeRow` already
  /// threads to every depth for enumeration).
  func createLocalFolder(name: String, in parentURL: URL, rootBookmark: Data) {
    withLocalFolderScope(rootBookmark) { _ in
      _ = try LocalFileOperations.createFolder(named: name, in: parentURL)
    }
  }

  /// Rename `folderURL` in place. Updates `SavedFolderStore` when the
  /// renamed folder is itself a top-level saved folder (its `id` — the
  /// path — no longer matches after the move, so a plain in-place edit
  /// isn't possible; the old entry is dropped and a fresh one inserted
  /// with a freshly-minted bookmark for the new path).
  func renameLocalFolder(_ folderURL: URL, to newName: String, rootBookmark: Data) {
    withLocalFolderScope(rootBookmark) { root in
      let renamed = try LocalFileOperations.renameFolder(folderURL, to: newName)
      reconcileSavedFolder(oldPath: folderURL.path, newURL: renamed, root: root)
      if librarySelection == .folder(path: folderURL.path) {
        librarySelection = .folder(path: renamed.path)
        libraryTitle = renamed.lastPathComponent
      } else if let descendantSuffix = selectionPath(under: folderURL) {
        // The grid was showing a DESCENDANT of the renamed folder
        // (review finding, jules) — an exact-path check alone misses
        // this, leaving `librarySelection` pointing at a path that
        // no longer exists once the ancestor moved. Rewrite it onto
        // the same relative descendant under the new location.
        let newDescendant = renamed.appendingPathComponent(descendantSuffix)
        librarySelection = .folder(path: newDescendant.path)
      }
    }
  }

  /// Move `folderURL` to Trash — the real OS Trash on macOS, `.maple/trash`
  /// on iOS/iPadOS (see `LocalFileOperations.deleteFolder`'s `#if os`
  /// split). Recursive: the whole subtree moves as one directory move.
  func trashLocalFolder(_ folderURL: URL, rootBookmark: Data) {
    withLocalFolderScope(rootBookmark) { root in
      _ = try LocalFileOperations.deleteFolder(folderURL, libraryRoot: root)
      if SavedFolderStore.load().contains(where: { $0.path == folderURL.path }) {
        SavedFolderStore.remove(path: folderURL.path)
      }
      // Trashing the exact selected folder, OR any of its ancestors
      // (review finding, jules — the exact-path check alone left a
      // descendant selection dangling on a now-deleted path), leaves
      // nothing left to show. Fall back to the same cold-start pick
      // the app uses when a saved selection turns out to be gone.
      if librarySelection == .folder(path: folderURL.path) || selectionPath(under: folderURL) != nil
      {
        Task { @MainActor in await autoPickInitialSource() }
      }
    }
  }

  /// If `librarySelection` is a folder strictly inside `ancestorURL`,
  /// returns its path relative to `ancestorURL` (e.g. selection
  /// `/A/B/C`, `ancestorURL` `/A` → `"B/C"`). `nil` when the selection
  /// isn't a folder, or isn't under `ancestorURL` at all. Shared with
  /// `AppShell+FolderMove.swift` (#2847).
  func selectionPath(under ancestorURL: URL) -> String? {
    guard case .folder(let selectedPath) = librarySelection, selectedPath != ancestorURL.path else {
      return nil
    }
    let prefix = ancestorURL.path.hasSuffix("/") ? ancestorURL.path : ancestorURL.path + "/"
    guard selectedPath.hasPrefix(prefix) else { return nil }
    return String(selectedPath.dropFirst(prefix.count))
  }

  /// Resolves a saved folder's security-scope bookmark to its URL —
  /// `nil` (with the shell's error banner set) when it no longer
  /// resolves. Shared with `AppShell+FolderMove.swift` (#2847).
  func resolveFolderBookmark(_ rootBookmark: Data) -> URL? {
    var isStale = false
    #if os(macOS)
      let root = try? URL(
        resolvingBookmarkData: rootBookmark, options: .withSecurityScope,
        relativeTo: nil, bookmarkDataIsStale: &isStale)
    #else
      let root = try? URL(
        resolvingBookmarkData: rootBookmark, options: [],
        relativeTo: nil, bookmarkDataIsStale: &isStale)
    #endif
    if root == nil {
      browseVM.loadError = FileOperationError.sourceMissing(
        "folder's saved bookmark could not be resolved")
    }
    return root
  }

  /// Resolves `rootBookmark`, claims security scope for the duration of
  /// `body`, runs it, releases scope, and bumps `folderRefreshGeneration`
  /// on success so the sidebar re-enumerates. Errors surface through the
  /// same `browseVM.loadError` banner the rest of the shell uses.
  func withLocalFolderScope(_ rootBookmark: Data, _ body: (URL) throws -> Void) {
    guard let root = resolveFolderBookmark(rootBookmark) else { return }
    let accessing = root.startAccessingSecurityScopedResource()
    defer { if accessing { root.stopAccessingSecurityScopedResource() } }
    do {
      try body(root)
      folderRefreshGeneration += 1
    } catch {
      browseVM.loadError = error
    }
  }

  /// Drop the saved entry at `oldPath` and, if it was a top-level saved
  /// folder, insert a fresh one at `newURL` with a newly-minted bookmark
  /// (the old bookmark is bound to the old path and won't resolve).
  /// No-op for a descendant rename — only top-level folders live in
  /// `SavedFolderStore`.
  private func reconcileSavedFolder(oldPath: String, newURL: URL, root: URL) {
    guard let existing = SavedFolderStore.load().first(where: { $0.path == oldPath }) else {
      return
    }
    #if os(macOS)
      let bookmark = try? newURL.bookmarkData(
        options: .withSecurityScope,
        includingResourceValuesForKeys: nil, relativeTo: nil)
    #else
      let bookmark = try? newURL.bookmarkData(includingResourceValuesForKeys: nil, relativeTo: nil)
    #endif
    // Bail BEFORE removing the old entry (review finding, jules): if
    // minting a bookmark for the renamed URL fails, the old entry must
    // stay in place rather than the folder silently vanishing from the
    // sidebar. Better a stale path than a dropped folder.
    guard let bookmark else { return }
    SavedFolderStore.remove(path: oldPath)
    SavedFolderStore.upsert(
      SavedFolder(
        path: newURL.path,
        displayName: newURL.lastPathComponent,
        bookmark: bookmark,
        lastOpened: existing.lastOpened
      ))
  }

  // MARK: - SMB

  /// New Folder inside `parentPath` (share-relative — `"/"` for the share
  /// root, or a subfolder path from the tree, #2697).
  func createSMBFolder(name: String, share: SMBCredentialStore.SavedShare, parentPath: String = "/")
  {
    Task { @MainActor in
      guard let creds = await SMBCredentialStore.shared.credentials(for: share) else {
        browseVM.loadError = FileOperationError.sourceMissing(
          "SMB credentials for \(share.host)/\(share.share) — reconnect from the sidebar first")
        return
      }
      do {
        _ = try await SMBSource.createFolder(named: name, in: parentPath, credentials: creds)
        folderRefreshGeneration += 1
        // If this share is the one currently open, refresh the grid
        // so the new folder is visible without a manual reconnect —
        // the SMB source itself has no change-watcher to pick it up.
        if case .smbShare(let current) = librarySelection, current == share {
          connectSavedSMB(share)
        }
      } catch {
        browseVM.loadError = error
      }
    }
  }

  /// Rename an SMB subfolder in place (#2697).
  func renameSMBFolder(_ path: String, to newName: String, share: SMBCredentialStore.SavedShare) {
    guard FilenameValidation.isValidPathComponent(newName) else {
      browseVM.loadError = FileOperationError.invalidName(newName)
      return
    }
    Task { @MainActor in
      guard let creds = await SMBCredentialStore.shared.credentials(for: share) else {
        browseVM.loadError = FileOperationError.sourceMissing(
          "SMB credentials for \(share.host)/\(share.share) — reconnect from the sidebar first")
        return
      }
      do {
        _ = try await SMBSource.renameFolder(path, to: newName, credentials: creds)
        folderRefreshGeneration += 1
        if case .smbShare(let current) = librarySelection, current == share {
          connectSavedSMB(share)
        }
      } catch {
        browseVM.loadError = error
      }
    }
  }

  /// Recursively move an SMB subfolder into `.maple/trash` (#2697).
  func trashSMBFolder(_ path: String, share: SMBCredentialStore.SavedShare) {
    Task { @MainActor in
      guard let creds = await SMBCredentialStore.shared.credentials(for: share) else {
        browseVM.loadError = FileOperationError.sourceMissing(
          "SMB credentials for \(share.host)/\(share.share) — reconnect from the sidebar first")
        return
      }
      do {
        _ = try await SMBSource.trashFolder(path, credentials: creds)
        folderRefreshGeneration += 1
        if case .smbShare(let current) = librarySelection, current == share {
          connectSavedSMB(share)
        }
      } catch {
        browseVM.loadError = error
      }
    }
  }

  /// Lazy-load one SMB tree row's subfolder children (#2697), for a
  /// share the app may not currently have open — backs
  /// `SMBFolderTreeRow`'s `onListDir`. Returns `nil` (rather than
  /// throwing) on any failure so the row shows its "couldn't load"
  /// state instead of crashing.
  func listSMBSubdirectories(
    share: SMBCredentialStore.SavedShare, path: String
  ) async -> [SMBFileOperations.DirEntry]? {
    guard let creds = await SMBCredentialStore.shared.credentials(for: share) else { return nil }
    return try? await SMBSource.listSubdirectories(at: path, credentials: creds)
  }
}
