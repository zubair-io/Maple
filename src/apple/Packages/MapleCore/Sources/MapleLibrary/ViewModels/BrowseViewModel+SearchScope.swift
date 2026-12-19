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

  /// The scopes the chip's menu offers here, narrowest first. The folder's
  /// own photos stay offered even when it has none, so a widened folder of
  /// folders can always go back to its tiles. Everywhere needs a source
  /// that reaches past this folder.
  public var searchScopeChoices: [BrowseSearchScope] {
    let reachesPast =
      currentScopeRoot.map { $0.standardizedFileURL != currentFolderURL?.standardizedFileURL }
      ?? false
    return BrowseSearchScope.allCases.filter { choice in
      switch choice {
      case .folder, .inside: true
      case .everywhere: reachesPast
      }
    }
  }

  /// Keeps `newScope` for this folder. The host then reloads the folder
  /// through its usual path, so caches and open sessions follow; returns
  /// the folder to reload, or nil when nothing changed.
  public func chooseSearchScope(_ newScope: BrowseSearchScope) -> URL? {
    guard offersSearchScope, newScope != searchScope, let folder = currentFolderURL else {
      return nil
    }
    searchScopes[arrangementKey] = newScope
    return folder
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

  /// Walks the widest scope once, reads the facts of the photos it finds,
  /// and counts the query's matches in each wider scope. Facts already read
  /// for this listing or an earlier count are reused; a photo whose facts
  /// can't be read is left out of every count, so no scope offers a match
  /// that would then fail to load.
  public func countSearchScopes(
    read: @escaping @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  ) async {
    guard offersSearchScope, let folder = currentFolderURL else { return }
    let key = searchScopeCountKey
    if let counted = searchScopeCounts, counted.key == key { return }
    let sourceRoot = currentScopeRoot ?? folder
    let wider = searchScopeChoices.filter { $0 != searchScope }
    guard !wider.isEmpty else { return }
    let walkRoot = wider.contains(.everywhere) ? sourceRoot : folder
    let photos: [AssetRef]
    do {
      photos = try await FolderWalk.photosBelow(
        walkRoot, scope: sourceRoot, stacksPairs: stacksRawJpegPairs())
    } catch {
      return
    }
    let folderPath = folder.standardizedFileURL.path
    let inScope: [BrowseSearchScope: [AssetRef]] = Dictionary(
      uniqueKeysWithValues: wider.map { scope in
        (
          scope,
          photos.filter { photo in
            guard let path = photo.primaryURL?.standardizedFileURL else { return false }
            return switch scope {
            case .folder: path.deletingLastPathComponent().path == folderPath
            case .inside: path.path.hasPrefix(folderPath + "/")
            case .everywhere: true
            }
          }
        )
      })
    guard let matched = try? await matches(among: photos, read: read) else { return }
    guard key == searchScopeCountKey, !Task.isCancelled else { return }
    searchScopeCounts = (
      key,
      inScope.mapValues { scoped in
        scoped.filter { $0.primaryURL.map { matched.contains($0.path) } ?? false }.count
      }
    )
  }

  /// The paths of `photos` the query matches, reading facts eight at a time.
  private func matches(
    among photos: [AssetRef],
    read: @escaping @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  ) async throws -> Set<String> {
    guard !query.isEmpty else { return Set(photos.compactMap(\.primaryURL?.path)) }
    let listed = Dictionary(
      assets.compactMap { asset in asset.primaryURL.map { ($0.path, asset.id) } },
      uniquingKeysWith: { first, _ in first })
    let kept = gridFilterFacts
    let earlier = searchScopeFacts
    let load: @Sendable (AssetRef) async -> ScopeFact = { photo in
      let path = photo.primaryURL?.path ?? ""
      let stamp = GridFilterSidecarStamp.current(for: photo)
      let reused =
        listed[path].flatMap { kept.reusableMetadata(for: $0, stamp: stamp) }
        ?? earlier[path].flatMap { $0.stamp == stamp ? $0.metadata : nil }
      let metadata = if let reused { reused } else { try? await read(photo) }
      return ScopeFact(path: path, stamp: stamp, metadata: metadata)
    }
    let loaded = try await withThrowingTaskGroup(of: ScopeFact.self) { group in
      var pending = photos.makeIterator()
      for _ in 0..<min(8, photos.count) {
        if let photo = pending.next() { group.addTask { await load(photo) } }
      }
      var read: [ScopeFact] = []
      read.reserveCapacity(photos.count)
      while let item = try await group.next() {
        try Task.checkCancellation()
        read.append(item)
        if let photo = pending.next() { group.addTask { await load(photo) } }
      }
      return read
    }
    let readable = loaded.compactMap { fact in fact.metadata.map { (fact.path, fact.stamp, $0) } }
    searchScopeFacts = Dictionary(
      readable.map { ($0.0, (stamp: $0.1, metadata: $0.2)) },
      uniquingKeysWith: { first, _ in first })
    let byPath = Dictionary(readable.map { ($0.0, $0.2) }, uniquingKeysWith: { first, _ in first })
    let readPhotos = photos.filter { byPath[$0.primaryURL?.path ?? ""] != nil }
    let facts = readPhotos.map { photo in
      let metadata = byPath[photo.primaryURL?.path ?? ""]
      return BrowseQuery.Facts(
        asset: photo, culling: metadata?.culling ?? CullingState(),
        edited: metadata?.hasEdits ?? false, camera: metadata?.camera ?? "")
    }
    let outcome = BrowseQuery.run(query, over: facts, withCounts: false) ?? .empty
    return Set(
      zip(readPhotos, outcome.matches).compactMap { photo, hit in
        hit ? photo.primaryURL?.path : nil
      })
  }

  public var searchScopeCountKey: SearchScopeCountKey {
    SearchScopeCountKey(
      folder: currentFolderURL?.path ?? "", scope: searchScope, query: query,
      listing: listingGeneration, facts: gridFilterFactsRevision)
  }
}

private struct ScopeFact: Sendable {
  let path: String
  let stamp: GridFilterSidecarStamp?
  let metadata: GridFilterMetadata?
}

public struct SearchScopeCountKey: Equatable, Sendable {
  let folder: String
  let scope: BrowseSearchScope
  let query: String
  let listing: UInt64
  /// Moves when the listing's facts are read again, so a changed rating,
  /// flag or edit is counted afresh.
  let facts: UInt64
}
