import Foundation

/// The scope chip (#6736): which folders a local listing reads, kept per
/// folder for the session, with each wider scope's match count.
extension BrowseViewModel {
  public var searchScope: BrowseSearchScope {
    offersSearchScope ? searchScopes[arrangementKey] ?? .folder : .folder
  }

  /// Only a local folder can widen; a Photos library or host listing has no
  /// folders below it to read.
  public var offersSearchScope: Bool { currentFolderURL != nil }

  /// The scopes the chip's menu offers here, narrowest first: the folder's
  /// own photos only when it has some (or is already chosen), and
  /// Everywhere only when the source reaches past this folder.
  public var searchScopeChoices: [BrowseSearchScope] {
    let reachesPast =
      currentScopeRoot.map { $0.standardizedFileURL != currentFolderURL?.standardizedFileURL }
      ?? false
    return BrowseSearchScope.allCases.filter { choice in
      switch choice {
      case .folder: folderOwnPhotoCount > 0 || searchScope == .folder
      case .inside: true
      case .everywhere: reachesPast
      }
    }
  }

  public func setSearchScope(_ newScope: BrowseSearchScope) async {
    guard offersSearchScope, newScope != searchScope, let folder = currentFolderURL else { return }
    searchScopes[arrangementKey] = newScope
    await loadFolder(url: folder)
  }

  /// The photos the listing would show in `scope` for the current query,
  /// once `countSearchScopes(read:)` has counted them.
  public func searchScopeCount(_ scope: BrowseSearchScope) -> Int? {
    guard scope != searchScope else { return gridAssets(sessions: [:]).count }
    guard let counted = searchScopeCounts, counted.key == searchScopeCountKey else { return nil }
    return counted.counts[scope]
  }

  /// The next wider scopes that would find something for the query,
  /// inside this folder first, then everywhere, with their counts.
  public var widerSearchScopes: [(scope: BrowseSearchScope, count: Int)] {
    let order: [BrowseSearchScope] =
      switch searchScope {
      case .folder: [.inside, .everywhere]
      case .inside: [.everywhere]
      case .everywhere: []
      }
    return order.filter(searchScopeChoices.contains).compactMap { scope in
      searchScopeCount(scope).flatMap { $0 > 0 ? (scope, $0) : nil }
    }
  }

  /// Reads every wider scope's photos and their facts, and counts the ones
  /// the query matches. Facts already read for this listing are reused.
  public func countSearchScopes(
    read: @escaping @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  ) async {
    guard offersSearchScope, let folder = currentFolderURL else { return }
    let key = searchScopeCountKey
    if let counted = searchScopeCounts, counted.key == key { return }
    let sourceRoot = currentScopeRoot ?? folder
    let stacksPairs = stacksRawJpegPairs()
    let current = searchScope
    let kept = gridFilterFacts
    let wider = searchScopeChoices.filter { $0 != current }
    var counts: [BrowseSearchScope: Int] = [:]
    do {
      for scope in wider {
        let photos =
          scope == .folder
          ? try await FolderWalk.list(folder, scope: sourceRoot, stacksPairs: stacksPairs).photos
          : try await FolderWalk.photosBelow(
            scope == .everywhere ? sourceRoot : folder, scope: sourceRoot,
            stacksPairs: stacksPairs)
        try Task.checkCancellation()
        counts[scope] = try await matchCount(of: photos, kept: kept, read: read)
      }
    } catch {
      return
    }
    guard key == searchScopeCountKey, !Task.isCancelled else { return }
    searchScopeCounts = (key, counts)
  }

  /// Reads eight photos' facts at a time, as the listing's own filter does.
  private func matchCount(
    of photos: [AssetRef], kept: GridFilterFactCache,
    read: @escaping @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  ) async throws -> Int {
    guard !query.isEmpty else { return photos.count }
    let load: @Sendable (Int, AssetRef) async throws -> (Int, BrowseQuery.Facts) = { index, photo in
      let reused = kept.reusableMetadata(
        for: photo.id, stamp: GridFilterSidecarStamp.current(for: photo))
      let metadata = if let reused { reused } else { try await read(photo) }
      return (
        index,
        BrowseQuery.Facts(
          asset: photo, culling: metadata.culling, edited: metadata.hasEdits,
          camera: metadata.camera)
      )
    }
    let facts = try await withThrowingTaskGroup(of: (Int, BrowseQuery.Facts).self) { group in
      var pending = photos.enumerated().makeIterator()
      for _ in 0..<min(8, photos.count) {
        if let (index, photo) = pending.next() { group.addTask { try await load(index, photo) } }
      }
      var read: [(Int, BrowseQuery.Facts)] = []
      read.reserveCapacity(photos.count)
      while let item = try await group.next() {
        try Task.checkCancellation()
        read.append(item)
        if let (index, photo) = pending.next() { group.addTask { try await load(index, photo) } }
      }
      return read.sorted { $0.0 < $1.0 }.map(\.1)
    }
    let outcome = BrowseQuery.run(query, over: facts, withCounts: false) ?? .empty
    return outcome.matches.filter { $0 }.count
  }

  public var searchScopeCountKey: SearchScopeCountKey {
    SearchScopeCountKey(
      folder: currentFolderURL?.path ?? "", scope: searchScope, query: query,
      listing: listingGeneration)
  }
}

public struct SearchScopeCountKey: Equatable, Sendable {
  let folder: String
  let scope: BrowseSearchScope
  let query: String
  let listing: UInt64
}
