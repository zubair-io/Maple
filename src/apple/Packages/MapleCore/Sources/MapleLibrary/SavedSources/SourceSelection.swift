// SourceSelection.swift — lightweight enum describing which kind of
// ImageSource the user has selected in the sidebar, plus UserDefaults glue
// so the app re-opens to the last-used source.
//
// Passwords + security-scoped bookmarks live in their own stores
// (Keychain for SMB; the FilesystemSource bookmark helper for
// file folders). This type stores only the identifying token: a URL, an
// SMB share tuple, a PhotoKit flag, or the bytes an app's own source saved.

import Foundation

// MARK: - SourceSelection

public enum SourceSelection: Sendable, Equatable {
  case filesystem(bookmark: Data)
  case photoKit
  case photoKitFilter(PhotoKitFilter)
  case smb(SMBCredentialStore.SavedShare)
  /// A source the app supplies. Maple keeps `payload`, which is JSON the app
  /// wrote, and hands it back on restore without reading it. `kind` names
  /// whose it is.
  case host(kind: String, payload: Data)
}

// MARK: - Saved form

/// A selection is saved as a JSON object with one key, the case's name. The
/// four cases Maple owns keep the shape `Codable` has always given them. Any
/// other key is a host selection: its name is the kind and its value, byte for
/// byte, is the payload. So a host's selection is written the way a build that
/// knew that source by name wrote it, and each reads the other's.
extension SourceSelection {
  private enum Owned: Codable {
    case filesystem(bookmark: Data)
    case photoKit
    case photoKitFilter(PhotoKitFilter)
    case smb(SMBCredentialStore.SavedShare)

    static let names: Set<String> = ["filesystem", "photoKit", "photoKitFilter", "smb"]
  }

  public init?(savedData: Data) {
    guard let saved = SavedObject(savedData) else { return nil }
    guard Owned.names.contains(saved.key) else {
      self = .host(kind: saved.key, payload: saved.value)
      return
    }
    switch try? JSONDecoder().decode(Owned.self, from: savedData) {
    case .filesystem(let bookmark): self = .filesystem(bookmark: bookmark)
    case .photoKit: self = .photoKit
    case .photoKitFilter(let filter): self = .photoKitFilter(filter)
    case .smb(let share): self = .smb(share)
    case nil: return nil
    }
  }

  /// Nil for a host selection whose kind is one of Maple's own names or
  /// whose payload is not JSON.
  public var savedData: Data? {
    switch self {
    case .filesystem(let bookmark): try? JSONEncoder().encode(Owned.filesystem(bookmark: bookmark))
    case .photoKit: try? JSONEncoder().encode(Owned.photoKit)
    case .photoKitFilter(let filter): try? JSONEncoder().encode(Owned.photoKitFilter(filter))
    case .smb(let share): try? JSONEncoder().encode(Owned.smb(share))
    case .host(let kind, let payload):
      Owned.names.contains(kind) ? nil : SavedObject.data(key: kind, value: payload)
    }
  }
}

/// A JSON object with exactly one key, split into the key and the value's own bytes.
private struct SavedObject {
  let key: String
  let value: Data

  init?(_ data: Data) {
    guard let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
      object.count == 1, let key = object.keys.first,
      let text = String(data: data, encoding: .utf8),
      let open = text.firstIndex(of: "{"), let close = text.lastIndex(of: "}"),
      let keyEnd = Self.endOfString(in: text, after: open),
      let colon = text[keyEnd...].firstIndex(of: ":")
    else { return nil }
    let value = text[text.index(after: colon)..<close].trimmingCharacters(in: .whitespacesAndNewlines)
    self.key = key
    self.value = Data(value.utf8)
  }

  static func data(key: String, value: Data) -> Data? {
    guard (try? JSONSerialization.jsonObject(with: value, options: .fragmentsAllowed)) != nil,
      let name = try? JSONEncoder().encode(key)
    else { return nil }
    return Data("{".utf8) + name + Data(":".utf8) + value + Data("}".utf8)
  }

  /// The index just past the first JSON string after `start`.
  private static func endOfString(in text: String, after start: String.Index) -> String.Index? {
    guard let quote = text[start...].firstIndex(of: "\"") else { return nil }
    var escaped = false
    for index in text[text.index(after: quote)...].indices {
      if escaped {
        escaped = false
      } else if text[index] == "\\" {
        escaped = true
      } else if text[index] == "\"" {
        return text.index(after: index)
      }
    }
    return nil
  }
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
    defaults.data(forKey: key).flatMap(SourceSelection.init(savedData:))
  }

  public static func save(_ selection: SourceSelection, to defaults: UserDefaults = .standard) {
    guard let data = selection.savedData else { return }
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
