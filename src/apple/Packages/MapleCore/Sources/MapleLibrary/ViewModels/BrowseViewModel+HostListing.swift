// BrowseViewModel+HostListing.swift — one level of a library the app lists
// itself: its own assets and the folders under them.

import Foundation

extension BrowseViewModel {
  /// What the app listed for one level of its own source.
  public struct HostListing: Sendable {
    public let assets: [AssetRef]
    /// The folders at this level. A folder in a source with no file URLs is
    /// named by a file URL whose path is the source's own path for it.
    public let subfolders: [URL]

    public init(assets: [AssetRef], subfolders: [URL] = []) {
      self.assets = assets
      self.subfolders = subfolders
    }
  }

  /// Puts a listing the app made itself on the grid. The newest load wins: a
  /// listing that finishes after a later load began is dropped. A thrown
  /// error becomes `loadError`, and Retry runs the same listing again. A load
  /// whose task was cancelled puts nothing on the grid, whether its listing
  /// threw or answered anyway.
  public func loadHostListing(
    from source: any ImageSource, _ list: @escaping @MainActor () async throws -> HostListing
  ) async {
    retryLoader = { [weak self] in
      guard let self else { return }
      await self.loadHostListing(from: source, list)
    }
    loadGeneration &+= 1
    let gen = loadGeneration
    isLoading = true
    defer {
      if gen == loadGeneration { isLoading = false }
    }

    do {
      let listing = try await list()
      guard gen == loadGeneration, !Task.isCancelled else { return }
      assets = listing.assets
      subfolders = listing.subfolders
      selectedID = nil
      currentSource = source
      loadError = nil
      photosAuthNeeded = false
      listingGeneration &+= 1
    } catch {
      guard gen == loadGeneration, !error.isCancellation else { return }
      loadError = error
    }
  }
}
