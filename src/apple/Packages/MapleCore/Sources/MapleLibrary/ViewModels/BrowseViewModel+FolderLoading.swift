import Foundation

public struct BrowseFolderUnavailableError: LocalizedError {
  public var errorDescription: String? {
    "This folder is temporarily unavailable. Reconnect its storage, then Retry."
  }
}

extension BrowseViewModel {
  /// Clear the previous source before folder setup suspends for cache or
  /// bookmark work. A PhotoKit filter must never page into the new folder.
  public func beginLoadingFilesystemFolder() {
    loadGeneration &+= 1
    invalidateGridFilterForAssetIdentityChange()
    assets = []
    subfolders = []
    selectedID = nil
    selectedIDs = []
    currentSource = nil
    pagedPhotoKitSource = nil
    photoKitNextOffset = 0
    photoKitTotalCount = 0
    finishPhotoKitPageLoad()
    loadError = nil
    photosAuthNeeded = false
    isLoading = true
  }

  /// Enumerate and construct refs off MainActor, including NAS metadata reads.
  /// Publish only if this request still owns the current folder generation.
  public func loadFolder(url: URL, prepareRetry: (@MainActor () async -> Void)? = nil) async {
    guard !Task.isCancelled else { return }
    retryLoader = { [weak self] in
      guard let self else { return }
      await prepareRetry?()
      await self.loadFolder(url: url, prepareRetry: prepareRetry)
    }
    beginLoadingFilesystemFolder()
    let gen = loadGeneration
    currentFolderURL = url

    isLoading = true
    defer {
      if gen == loadGeneration {
        isLoading = false
        folderEnumerationTask = nil
      }
    }
    let sourceRoot = currentScopeRoot ?? url
    let searchScope = self.searchScope
    let checkpoint = folderEnumerationCheckpoint
    let slots = folderEnumerationSlots
    let stacksPairs = stacksRawJpegPairs()
    // The user is looking at an empty grid until this returns: utility QoS
    // would put the walk on efficiency cores with throttled I/O (#6010).
    let widened = searchScope != .folder
    let walkRoot = searchScope == .everywhere ? sourceRoot : url
    let task = Task.detached(priority: .userInitiated) {
      () throws -> (photos: [AssetRef], folders: [URL], ownCount: Int) in
      try await slots.acquire()
      do {
        let listing = try await FolderWalk.list(
          url, scope: sourceRoot, stacksPairs: stacksPairs, readsPhotos: !widened,
          checkpoint: checkpoint)
        let refs =
          widened
          ? try await FolderWalk.photosBelow(
            walkRoot, scope: sourceRoot, stacksPairs: stacksPairs)
          : listing.photos
        await slots.release()
        return (refs, listing.folders, widened ? listing.photoFileCount : listing.photos.count)
      } catch {
        await slots.release()
        throw error
      }
    }
    folderEnumerationTask = task
    do {
      let (refs, subs, ownCount) = try await withTaskCancellationHandler {
        try await task.value
      } onCancel: {
        task.cancel()
      }
      try Task.checkCancellation()
      guard gen == loadGeneration else { return }
      assets = refs
      folderOwnPhotoCount = ownCount
      LaunchTimeline.shared.mark(.gridPublished)
      subfolders = subs
      // Don't auto-select the first image — the user should see the whole
      // folder contents first. Selection (highlight) happens on click; the
      // editor only opens on double-click.
      selectedID = nil
      loadError = nil
      photosAuthNeeded = false  // a folder is never the Photos-permission state (#3536)
      listingGeneration &+= 1
    } catch {
      guard !error.isCancellation, !Task.isCancelled, gen == loadGeneration else { return }
      // No folder is on screen once its listing fails: a host's header must
      // not stand in for the error and its Retry.
      currentFolderURL = nil
      loadError = error
    }
  }

  /// Re-reads only `url`'s subfolders, leaving its photos and scroll position
  /// alone: for a folder renamed, trashed or created beside a listing the
  /// user is not looking at.
  public func reloadSubfolders(of url: URL) async {
    let gen = loadGeneration
    let scope = currentScopeRoot ?? url
    let subs = await Task.detached(priority: .utility) { () -> [URL]? in
      let accessing = scope.startAccessingSecurityScopedResource()
      defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
      guard
        let contents = try? FileManager.default.contentsOfDirectory(
          at: url, includingPropertiesForKeys: [.isDirectoryKey], options: [.skipsHiddenFiles])
      else { return nil }
      return
        contents
        .filter { entry in
          !entry.lastPathComponent.hasPrefix(".")
            && (try? entry.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true
        }
        .sorted { $0.lastPathComponent < $1.lastPathComponent }
    }.value
    guard let subs, gen == loadGeneration, subs != subfolders else { return }
    subfolders = subs
  }
}
