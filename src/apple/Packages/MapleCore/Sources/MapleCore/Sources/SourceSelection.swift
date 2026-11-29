// SourceSelection.swift — lightweight enum describing which kind of
// ImageSource the user has selected in the sidebar, plus UserDefaults glue
// so the app re-opens to the last-used source.
//
// Passwords + security-scoped bookmarks live in their own stores
// (Keychain for SMB / SelfHosted; the FilesystemSource bookmark helper for
// file folders). This type stores only the identifying token: a URL, an
// SMB share tuple, or a PhotoKit flag.

import Foundation

// MARK: - SourceSelection

public enum SourceSelection: Sendable, Equatable, Codable {
  case filesystem(bookmark: Data)
  case photoKit
  case photoKitFilter(PhotoKitFilter)
  case smb(SMBCredentialStore.SavedShare)
  /// Maple Cloud library — server URL + folder ObjectId from /api/folders +
  /// the library's absolute filesystem path on the server (used by
  /// CloudSource to call `/api/fs/dir?path=…`). Persisted so cold-start
  /// can restore the listing without round-tripping `/api/folders` first
  /// (thumbs/previews still load it lazily — see `CloudAddressResolver`).
  case cloudLibrary(serverID: URL, folderID: String, libraryPath: String)
}

// MARK: - SourceSelectionStore

/// Set while the cold-start restore runs, so the loads it triggers (the restored
/// source and any fallback) persist their selection without counting as the user
/// choosing a source.
enum SourceRestoreScope {
  @TaskLocal static var isRestoring = false
}

/// Persists the last-used source so the app reopens where the user left off.
/// This is a static facade over `UserDefaults`; there's no in-memory state.
///
/// A second slot holds a folder the restore could not reach (an unmounted drive).
/// It is separate from the last source so the fallback shown meanwhile can never
/// overwrite it, and it is dropped as soon as the user picks any source themselves.
public enum SourceSelectionStore {
  private static let key = "app.justmaple.aperture.lastSource"
  private static let unreachableFolderKey = "app.justmaple.aperture.unreachableFolderBookmark"

  public static func load(from defaults: UserDefaults = .standard) -> SourceSelection? {
    guard let data = defaults.data(forKey: key) else { return nil }
    return try? JSONDecoder().decode(SourceSelection.self, from: data)
  }

  public static func save(_ selection: SourceSelection, to defaults: UserDefaults = .standard) {
    guard let data = try? JSONEncoder().encode(selection) else { return }
    defaults.set(data, forKey: key)
    if !SourceRestoreScope.isRestoring { clearUnreachableFolder(from: defaults) }
  }

  public static func clear(from defaults: UserDefaults = .standard) {
    defaults.removeObject(forKey: key)
  }

  /// Clears the last source only while it is still the one the caller read, so a
  /// source picked in the meantime survives.
  public static func clear(
    ifStill selection: SourceSelection, from defaults: UserDefaults = .standard
  ) {
    if load(from: defaults) == selection { clear(from: defaults) }
  }

  public static func loadUnreachableFolder(from defaults: UserDefaults = .standard) -> Data? {
    defaults.data(forKey: unreachableFolderKey)
  }

  public static func saveUnreachableFolder(
    _ bookmark: Data, to defaults: UserDefaults = .standard
  ) {
    defaults.set(bookmark, forKey: unreachableFolderKey)
  }

  public static func clearUnreachableFolder(from defaults: UserDefaults = .standard) {
    defaults.removeObject(forKey: unreachableFolderKey)
  }
}
