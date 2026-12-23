// SavedFolderBookmark.swift — resolves a saved folder's security-scoped
// bookmark and keeps the persisted copies of it current.
//
// macOS flags a bookmark stale when the folder moved or was renamed, or its
// volume came back at a new path. The bookmark still resolves once, but only
// a freshly created one keeps resolving, so the first successful resolve
// re-creates it and replaces the copy held by `SavedFolderStore` and
// `SourceSelectionStore`.

import Foundation

public enum SavedFolderBookmark {
  public enum Resolution: Sendable, Equatable {
    /// The folder is reachable. `bookmark` is the current one to persist and reuse.
    case resolved(url: URL, bookmark: Data)
    /// A real bookmark whose target cannot be reached right now: an unmounted
    /// drive, an offline network volume, a deleted folder. It may work again.
    case unavailable
    /// Corrupt data that is not a bookmark at all. It can never resolve.
    case invalid
  }

  #if os(macOS)
    private static let creationOptions: URL.BookmarkCreationOptions = .withSecurityScope
    private static let resolutionOptions: URL.BookmarkResolutionOptions = .withSecurityScope
  #else
    private static let creationOptions: URL.BookmarkCreationOptions = []
    private static let resolutionOptions: URL.BookmarkResolutionOptions = []
  #endif
  private static let unattendedOptions: URL.BookmarkResolutionOptions = [
    .withoutUI, .withoutMounting,
  ]

  public static func makeBookmark(for url: URL) throws -> Data {
    try url.bookmarkData(
      options: creationOptions, includingResourceValuesForKeys: nil, relativeTo: nil)
  }

  /// Whether the bookmarked folder is now at `path`, asked with no UI, no
  /// mounting and nothing re-saved; false when it can't be reached.
  static func isBookmark(_ bookmark: Data, of path: String) -> Bool {
    var isStale = false
    guard
      let url = try? URL(
        resolvingBookmarkData: bookmark, options: resolutionOptions.union(unattendedOptions),
        relativeTo: nil, bookmarkDataIsStale: &isStale)
    else { return false }
    return url.resolvingSymlinksInPath().path
      == URL(fileURLWithPath: path).resolvingSymlinksInPath().path
  }

  /// Persists a re-created bookmark when the system reports the stored one stale.
  ///
  /// `.invalid` is the one verdict that makes the restore forget a source, so it
  /// takes two independent signals: the resolve fails with the corrupt-data error
  /// and the data no longer reads as a bookmark. Anything else, such as an
  /// unmounted volume or a Files-provider folder whose bookmark caches no path, is
  /// `.unavailable` and stays remembered.
  ///
  /// An `isUnattended` resolve (the cold-start restore) never mounts a volume or
  /// shows UI, so an unmounted network volume is reported `.unavailable` instead of
  /// blocking the launch while it mounts.
  public static func resolve(
    _ bookmark: Data, defaults: UserDefaults = .standard, isUnattended: Bool = false
  ) -> Resolution {
    resolve(
      bookmark, defaults: defaults, isUnattended: isUnattended, refresh: refreshedBookmark(for:))
  }

  static func resolve(
    _ bookmark: Data, defaults: UserDefaults, isUnattended: Bool = false,
    refresh: (URL) -> Data?
  ) -> Resolution {
    var isStale = false
    let url: URL
    do {
      url = try URL(
        resolvingBookmarkData: bookmark,
        options: isUnattended ? resolutionOptions.union(unattendedOptions) : resolutionOptions,
        relativeTo: nil, bookmarkDataIsStale: &isStale)
    } catch {
      let reportsCorruptData = (error as? CocoaError)?.code == .fileReadCorruptFile
      let readsAsBookmark =
        URL.resourceValues(forKeys: [.pathKey], fromBookmarkData: bookmark)?.path != nil
      return reportsCorruptData && !readsAsBookmark ? .invalid : .unavailable
    }
    guard isStale, let fresh = refresh(url) else {
      return .resolved(url: url, bookmark: bookmark)
    }
    replaceStoredCopies(of: bookmark, with: fresh, defaults: defaults)
    return .resolved(url: url, bookmark: fresh)
  }

  /// The bookmark to persist for a folder the user just picked or opened. It
  /// claims the folder's scope only while the bookmark is made, so saving a
  /// folder never needs a `FilesystemSource` and its full index walk (A54).
  public static func makeScopedBookmark(for url: URL) throws -> Data {
    let accessing = url.startAccessingSecurityScopedResource()
    defer { if accessing { url.stopAccessingSecurityScopedResource() } }
    return try makeBookmark(for: url)
  }

  private static func refreshedBookmark(for url: URL) -> Data? {
    try? makeScopedBookmark(for: url)
  }

  private static func replaceStoredCopies(
    of old: Data, with fresh: Data, defaults: UserDefaults
  ) {
    for folder in SavedFolderStore.load(from: defaults) where folder.bookmark == old {
      SavedFolderStore.upsert(
        SavedFolder(
          path: folder.path, displayName: folder.displayName, bookmark: fresh,
          lastOpened: folder.lastOpened),
        into: defaults)
    }
    if SourceSelectionStore.load(from: defaults) == .filesystem(bookmark: old) {
      SourceSelectionStore.save(.filesystem(bookmark: fresh), to: defaults)
    }
  }
}

extension SavedFolderBookmark {
  /// The most recently opened saved folder the launch fallback can open, or nil when
  /// the fallback should move on. A folder whose bookmark does not resolve right now
  /// is skipped: an unplugged drive (unavailable) and a corrupt bookmark (invalid)
  /// alike, so the launch never opens with a permission error. Skipping changes
  /// nothing: the entry stays in the saved folders list, and a drive that is only
  /// away is still the remembered source for when it returns.
  public static func mostRecentUsableFolder(
    defaults: UserDefaults = .standard
  ) -> SavedFolder? {
    SavedFolderStore.load(from: defaults)
      .sorted { $0.lastOpened > $1.lastOpened }
      .first { folder in
        if case .resolved = resolve(folder.bookmark, defaults: defaults, isUnattended: true) {
          return true
        }
        return false
      }
  }
}
