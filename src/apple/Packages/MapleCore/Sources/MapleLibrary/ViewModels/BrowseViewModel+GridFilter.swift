import Foundation
import MapleEditModel

extension BrowseViewModel {
  /// The Show-row preset the query is exactly, if any.
  public var gridFilter: GridFilter? {
    get { GridFilter.allCases.first { $0.query == query } }
    set { query = (newValue ?? .all).query }
  }

  public func invalidateGridFilterForAssetIdentityChange() {
    gridFilterAssetIdentityGeneration &+= 1
    gridFilterFacts = .empty
    gridFilterLoadGeneration &+= 1
    if !query.isEmpty { gridFilterLoading = true }
  }

  public func selectGridFilter(_ filter: GridFilter) {
    setQuery(filter.query)
  }

  /// Replaces the query. Facts already read for this listing are kept, so
  /// typing filters at once; a listing still unread shows as loading.
  public func setQuery(_ newQuery: String) {
    guard query != newQuery else { return }
    query = newQuery
    selectedIDs = []
    selectedID = nil
    UserDefaults.standard.set(newQuery, forKey: "browse.query")
    gridFilterError = nil
    gridFilterLoading =
      !newQuery.isEmpty && (assets.isEmpty || gridFilterMetadata.count != assets.count)
  }

  /// Sets or clears one facet's token, keeping the rest of the query.
  public func setQueryFacet(_ facet: BrowseQuery.Facet, to value: String?) {
    setQuery(BrowseQuery.setting(facet, to: value, in: query))
  }

  /// Load metadata for the whole listing before showing filtered results.
  /// Visible-cell session hydration alone misses every offscreen match.
  /// `forCounts` reads them with no query too, for menus that count.
  public func loadGridFilterMetadata(
    forCounts: Bool = false,
    read: @escaping @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata
  ) async {
    guard forCounts || !query.isEmpty else {
      gridFilterLoading = false
      return
    }
    gridFilterLoadGeneration &+= 1
    let generation = gridFilterLoadGeneration
    let listing = listingGeneration
    let listedAssets = assets
    let kept = gridFilterFacts
    gridFilterLoading = true
    gridFilterError = nil
    gridFilterMetadata = [:]

    let load: @Sendable (AssetRef) async throws -> GridFilterFactCache.Loaded = { asset in
      let stamp = GridFilterSidecarStamp.current(for: asset)
      let metadata =
        if let reused = kept.reusableMetadata(for: asset.id, stamp: stamp) {
          reused
        } else {
          try await read(asset)
        }
      return .init(id: asset.id, stamp: stamp, metadata: metadata)
    }

    do {
      var loaded: [GridFilterFactCache.Loaded] = []
      loaded.reserveCapacity(listedAssets.count)
      try await withThrowingTaskGroup(of: GridFilterFactCache.Loaded.self) { group in
        var next = listedAssets.makeIterator()
        for _ in 0..<min(8, listedAssets.count) {
          if let asset = next.next() {
            group.addTask { try await load(asset) }
          }
        }
        while let item = try await group.next() {
          try Task.checkCancellation()
          loaded.append(item)
          if let asset = next.next() {
            group.addTask { try await load(asset) }
          }
        }
      }
      guard generation == gridFilterLoadGeneration, listing == listingGeneration,
        !Task.isCancelled
      else { return }
      gridFilterFacts = GridFilterFactCache(loaded: loaded)
      gridFilterMetadata = loaded.reduce(into: [:]) { $0[$1.id] = $1.metadata }
      gridFilterLoading = false
      selectedIDs.formIntersection(Set(gridAssets(sessions: [:]).map(\.id)))
    } catch {
      guard generation == gridFilterLoadGeneration, listing == listingGeneration,
        !Task.isCancelled
      else { return }
      gridFilterError = error
      gridFilterLoading = false
    }
  }

  public func gridAssets(sessions: [AssetRef.ID: EditSession]) -> [AssetRef] {
    guard !query.isEmpty else { return assets }
    guard !gridFilterLoading, gridFilterError == nil,
      gridFilterMetadata.count == assets.count
    else { return [] }
    let matches = queryOutcome(sessions: sessions).matches
    guard matches.count == assets.count else { return [] }
    return zip(assets, matches).filter(\.1).map(\.0)
  }

  /// The query run over the listing: which photos match, and each facet's
  /// counts. Live edits in open sessions win over the facts read from disk.
  /// Runs again only when the query or a photo's facts change.
  public func queryOutcome(sessions: [AssetRef.ID: EditSession]) -> BrowseQuery.Outcome {
    let facts = assets.map { asset in
      let metadata = gridFilterMetadata[asset.id]
      let session = sessions[asset.id]
      let culling =
        session.flatMap { $0.hasLoadedSidecar ? $0.culling : nil }
        ?? metadata?.culling ?? CullingState()
      let edited = (metadata?.hasEdits ?? false) || (session != nil && asset.hasEdits)
      return BrowseQuery.Facts(
        asset: asset, culling: culling, edited: edited, camera: metadata?.camera ?? "")
    }
    if let memo = queryMemo, memo.query == query, memo.facts == facts {
      return memo.outcome
    }
    let outcome = BrowseQuery.run(query, over: facts) ?? .empty
    queryMemo = (query, facts, outcome)
    return outcome
  }
}
