import Foundation
import Testing

@testable import MapleCore
@testable import MapleLibrary

/// The scope chip (#6736): a widened scope lists the photos below the
/// folder, and each wider scope is counted for the current query.
@MainActor
@Suite struct BrowseSearchScopeTests {
  /// library/ holds a.jpg; library/trip/ holds b.jpg and day/c.jpg; library/other/ holds d.jpg.
  private func library() throws -> URL {
    let root = FileManager.default.temporaryDirectory
      .appendingPathComponent("scope-\(UUID().uuidString)", isDirectory: true)
    for path in ["a.jpg", "trip/b.jpg", "trip/day/c.jpg", "other/d.jpg", "trip/.maple/e.jpg"] {
      let url = root.appendingPathComponent(path)
      try FileManager.default.createDirectory(
        at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
      try Data(count: 10).write(to: url)
    }
    return root
  }

  private func reload(_ browse: BrowseViewModel, _ folder: URL?) async {
    guard let folder else {
      Issue.record("the scope did not change")
      return
    }
    await browse.loadFolder(url: folder)
  }

  private func names(_ browse: BrowseViewModel) -> [String] {
    browse.assets.compactMap(\.primaryURL?.lastPathComponent)
  }

  private func metadata(rejecting rejected: Set<String>)
    -> @MainActor @Sendable (AssetRef)
    async throws -> GridFilterMetadata
  {
    { asset in
      let name = asset.primaryURL?.lastPathComponent ?? ""
      return GridFilterMetadata(
        culling: CullingState(flag: rejected.contains(name) ? .reject : .none),
        hasEdits: false)
    }
  }

  @Test func eachScopeListsItsFolders() async throws {
    let root = try library()
    defer { try? FileManager.default.removeItem(at: root) }
    let browse = BrowseViewModel()
    browse.currentScopeRoot = root
    let trip = root.appendingPathComponent("trip", isDirectory: true)

    await browse.loadFolder(url: trip)
    #expect(names(browse) == ["b.jpg"])
    #expect(browse.subfolders.map(\.lastPathComponent) == ["day"])

    await reload(browse, browse.chooseSearchScope(.inside))
    #expect(names(browse) == ["b.jpg", "c.jpg"])
    #expect(browse.folderOwnPhotoCount == 1)

    await reload(browse, browse.chooseSearchScope(.everywhere))
    #expect(names(browse) == ["a.jpg", "d.jpg", "b.jpg", "c.jpg"])
  }

  @Test func theScopeIsKeptPerFolder() async throws {
    let root = try library()
    defer { try? FileManager.default.removeItem(at: root) }
    let browse = BrowseViewModel()
    browse.currentScopeRoot = root
    let trip = root.appendingPathComponent("trip", isDirectory: true)

    await browse.loadFolder(url: trip)
    await reload(browse, browse.chooseSearchScope(.inside))
    await browse.loadFolder(url: root.appendingPathComponent("other", isDirectory: true))
    #expect(browse.searchScope == .folder)
    await browse.loadFolder(url: trip)
    #expect(browse.searchScope == .inside)
    #expect(names(browse) == ["b.jpg", "c.jpg"])
  }

  @Test func theMenuOffersOnlyScopesThatReachFurther() async throws {
    let root = try library()
    defer { try? FileManager.default.removeItem(at: root) }
    let browse = BrowseViewModel()
    browse.currentScopeRoot = root

    await browse.loadFolder(url: root)
    #expect(browse.searchScopeChoices == [.folder, .inside])
    await reload(browse, browse.chooseSearchScope(.inside))
    #expect(browse.searchScopeChoices.contains(.folder))

    await browse.loadFolder(url: root.appendingPathComponent("trip/day", isDirectory: true))
    #expect(browse.searchScopeChoices == [.folder, .inside, .everywhere])
  }

  @Test func widerScopesAreCountedForTheQuery() async throws {
    let root = try library()
    defer { try? FileManager.default.removeItem(at: root) }
    let browse = BrowseViewModel()
    browse.currentScopeRoot = root
    let read = metadata(rejecting: ["c.jpg", "d.jpg"])

    await browse.loadFolder(url: root.appendingPathComponent("trip", isDirectory: true))
    browse.setQuery("flag:reject", remember: false)
    await browse.loadGridFilterMetadata(read: read)
    await browse.countSearchScopes(read: read)

    #expect(browse.searchScopeCount(.folder) == 0)
    #expect(browse.searchScopeCount(.inside) == 1)
    #expect(browse.searchScopeCount(.everywhere) == 2)
  }

  @Test func anUnreadablePhotoCountsAsNoMatch() async throws {
    let root = try library()
    defer { try? FileManager.default.removeItem(at: root) }
    let browse = BrowseViewModel()
    browse.currentScopeRoot = root
    let rejecting = metadata(rejecting: ["c.jpg", "d.jpg"])
    let read: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata = { asset in
      if asset.primaryURL?.lastPathComponent == "d.jpg" { throw CocoaError(.fileReadCorruptFile) }
      return try await rejecting(asset)
    }

    await browse.loadFolder(url: root.appendingPathComponent("trip", isDirectory: true))
    browse.setQuery("flag:reject", remember: false)
    await browse.loadGridFilterMetadata(read: rejecting)
    await browse.countSearchScopes(read: read)

    #expect(browse.searchScopeCount(.everywhere) == 1)
  }

  @Test func anUnreadablePhotoMatchesNoQuery() async throws {
    let root = try library()
    defer { try? FileManager.default.removeItem(at: root) }
    let browse = BrowseViewModel()
    browse.currentScopeRoot = root
    let plain = metadata(rejecting: [])
    let read: @MainActor @Sendable (AssetRef) async throws -> GridFilterMetadata = { asset in
      if asset.primaryURL?.lastPathComponent == "d.jpg" { throw CocoaError(.fileReadCorruptFile) }
      return try await plain(asset)
    }

    await browse.loadFolder(url: root.appendingPathComponent("trip", isDirectory: true))
    browse.setQuery("edited:no", remember: false)
    await browse.loadGridFilterMetadata(read: plain)
    await browse.countSearchScopes(read: read)

    #expect(browse.searchScopeCount(.everywhere) == 3)
  }

  @Test func freshFactsAreCountedAgain() async throws {
    let root = try library()
    defer { try? FileManager.default.removeItem(at: root) }
    let browse = BrowseViewModel()
    browse.currentScopeRoot = root

    await browse.loadFolder(url: root.appendingPathComponent("trip", isDirectory: true))
    browse.setQuery("flag:reject", remember: false)
    await browse.loadGridFilterMetadata(read: metadata(rejecting: ["c.jpg", "d.jpg"]))
    await browse.countSearchScopes(read: metadata(rejecting: ["c.jpg", "d.jpg"]))
    #expect(browse.searchScopeCount(.everywhere) == 2)

    let before = browse.searchScopeCountKey
    try Data("<x/>".utf8).write(
      to: SidecarPath.sidecarURL(for: root.appendingPathComponent("a.jpg")))
    let afterRating = metadata(rejecting: ["a.jpg", "c.jpg", "d.jpg"])
    await browse.loadGridFilterMetadata(read: afterRating)
    #expect(browse.searchScopeCountKey != before)
    await browse.countSearchScopes(read: afterRating)

    #expect(browse.searchScopeCount(.everywhere) == 3)
  }
}
