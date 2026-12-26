import Foundation

/// Where the open folder sits and what the folders inside it hold: the path
/// line, the folder tiles' counts and the count line of a folder of folders.
extension BrowseViewModel {
  /// The folders from the saved root down to the open one, the open one last.
  /// Only the open one when it is not inside the root; empty with no folder.
  public var folderTrail: [URL] {
    guard let current = currentFolderURL else { return [] }
    guard let root = currentScopeRoot else { return [current] }
    let top = Self.pathParts(of: root)
    let parts = Self.pathParts(of: current)
    guard parts.count > top.count, parts.starts(with: top) else { return [current] }
    return (0...(parts.count - top.count)).reversed().map { up in
      (0..<up).reduce(current) { url, _ in url.deletingLastPathComponent() }
    }
  }

  /// iOS spells its containers both `/private/var` and `/var`; a resolved
  /// bookmark and a listed child must compare equal.
  private static func pathParts(of url: URL) -> [String] {
    let parts = url.standardizedFileURL.pathComponents.filter { $0 != "/" }
    return parts.starts(with: ["private", "var"]) ? Array(parts.dropFirst()) : parts
  }

  public struct SubfolderCountKey: Equatable, Sendable {
    let folders: [URL]
    let listing: UInt64
    let request: UInt64
  }

  public var subfolderCountKey: SubfolderCountKey {
    SubfolderCountKey(
      folders: subfolders, listing: listingGeneration, request: subfolderCountRequest)
  }

  /// "3 photos", "1 photo" or "Empty" once `folder` is counted, or
  /// "21 originals" for a drone's panorama.
  public func holdingLabel(of folder: URL) -> String? {
    if let originals = subfolderOriginalCounts[folder] { return "\(originals) originals" }
    return subfolderPhotoCounts[folder].map {
      $0 == 0 ? "Empty" : Self.plural($0, "photo", "photos")
    }
  }

  /// Lists the open folder's subfolders and counts them again, after a
  /// folder was made, renamed or trashed, or photos moved between folders.
  public func refreshSubfolders() async {
    guard let folder = currentFolderURL else { return }
    if searchScope == .folder { await reloadSubfolders(of: folder) }
    subfolderCountRequest &+= 1
  }

  /// Counts each folder tile's own photos, a few folders at a time, then, for
  /// a folder with no photos of its own, everything below the tiles. A folder
  /// that can't be read stays uncounted.
  public func loadSubfolderCounts() async {
    let key = subfolderCountKey
    let kept = Set(key.folders)
    subfolderPhotoCounts = subfolderPhotoCounts.filter { kept.contains($0.key) }
    subfolderOriginalCounts = subfolderOriginalCounts.filter { kept.contains($0.key) }
    photosInsideCount = nil
    let scope = currentScopeRoot ?? currentFolderURL
    let stacksPairs = stacksRawJpegPairs()
    for start in stride(from: 0, to: key.folders.count, by: Self.countBatch) {
      let batch = key.folders[start..<min(start + Self.countBatch, key.folders.count)]
      let counted = await Self.offMain {
        batch.map {
          ($0, FolderWalk.holding(in: $0, scope: scope ?? $0, stacksPairs: stacksPairs))
        }
      }
      guard !Task.isCancelled, key == subfolderCountKey else { return }
      for (url, held) in counted {
        guard let held else { continue }
        subfolderPhotoCounts[url] = held.photos
        subfolderOriginalCounts[url] = held.originals
      }
    }
    guard assets.isEmpty, !key.folders.isEmpty else { return }
    let inside = await Self.offMain {
      key.folders.reduce(0) {
        $0
          + (FolderWalk.photoCount(
            in: $1, scope: scope ?? $1, stacksPairs: stacksPairs, below: true) ?? 0)
      }
    }
    guard !Task.isCancelled, key == subfolderCountKey else { return }
    photosInsideCount = inside
  }

  private static let countBatch = 24
}
