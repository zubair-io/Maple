import Foundation

/// Where the Mac Browse filter looks (#6736): the open folder's own photos,
/// every folder below it too, or the whole open source.
public enum BrowseSearchScope: String, CaseIterable, Codable, Sendable {
  case folder
  case inside
  case everywhere
}
