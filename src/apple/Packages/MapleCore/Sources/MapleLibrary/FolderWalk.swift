import Foundation
import MapleFormats
import MapleSources

/// Reads a local folder into Browse refs: one level for the folder itself,
/// or every folder below it for a widened scope (#6736). Runs off the main
/// actor and checks for cancellation between entries.
enum FolderWalk {
  struct Listing: Sendable {
    let photos: [AssetRef]
    let folders: [URL]
    /// How many photo files the folder holds, counted before any pairing.
    let photoFileCount: Int
  }

  /// `url`'s own photos and its subfolders, minus dotfolders like `.maple/`.
  /// Without `readsPhotos` only the folders and the photo count come back,
  /// for a widened listing that reads the photos in its own walk.
  static func list(
    _ url: URL, scope: URL, stacksPairs: Bool, readsPhotos: Bool = true,
    checkpoint: (@Sendable () async -> Void)? = nil
  ) async throws -> Listing {
    try Task.checkCancellation()
    let accessing = scope.startAccessingSecurityScopedResource()
    defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
    let fm = FileManager.default
    let contents: [URL]
    do {
      contents = try fm.contentsOfDirectory(
        at: url,
        includingPropertiesForKeys: [.isRegularFileKey, .isDirectoryKey, .fileSizeKey],
        options: [.skipsHiddenFiles])
    } catch {
      if !fm.fileExists(atPath: url.path) { throw BrowseFolderUnavailableError() }
      throw error
    }
    try Task.checkCancellation()
    await checkpoint?()
    try Task.checkCancellation()
    var folders: [URL] = []
    var files: [URL] = []
    for entry in contents where !entry.lastPathComponent.hasPrefix(".") {
      try Task.checkCancellation()
      if isDirectory(entry) {
        folders.append(entry)
      } else if isPhoto(entry) {
        files.append(entry)
      }
    }
    folders.sort { $0.lastPathComponent < $1.lastPathComponent }
    files.sort { $0.lastPathComponent < $1.lastPathComponent }
    let photos = readsPhotos ? try await refs(files, scope: scope, stacksPairs: stacksPairs) : []
    return Listing(photos: photos, folders: folders, photoFileCount: files.count)
  }

  /// Every photo in `root` and the folders below it, in path order.
  static func photosBelow(_ root: URL, scope: URL, stacksPairs: Bool) async throws -> [AssetRef] {
    try Task.checkCancellation()
    let accessing = scope.startAccessingSecurityScopedResource()
    defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
    let fm = FileManager.default
    guard fm.fileExists(atPath: root.path) else { throw BrowseFolderUnavailableError() }
    guard
      let walk = fm.enumerator(
        at: root, includingPropertiesForKeys: [.isRegularFileKey, .isDirectoryKey],
        options: [.skipsHiddenFiles, .skipsPackageDescendants])
    else { return [] }
    var files: [URL] = []
    while let entry = walk.nextObject() as? URL {
      try Task.checkCancellation()
      if !isDirectory(entry), isPhoto(entry) { files.append(entry) }
    }
    files.sort { $0.path.localizedStandardCompare($1.path) == .orderedAscending }
    return try await refs(files, scope: scope, stacksPairs: stacksPairs)
  }

  /// How many photos `folder` shows, a RAW and its JPEG as one when they are
  /// stacked; with `below`, those of every folder inside it too. Nil when it
  /// can't be read or the caller goes away.
  static func photoCount(
    in folder: URL, scope: URL, stacksPairs: Bool, below: Bool = false
  ) -> Int? {
    photoPaths(in: folder, scope: scope, below: below).map {
      photoCount(of: $0, stacksPairs: stacksPairs)
    }
  }

  private static func photoPaths(in folder: URL, scope: URL, below: Bool = false) -> [String]? {
    let accessing = scope.startAccessingSecurityScopedResource()
    defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
    let options: FileManager.DirectoryEnumerationOptions =
      below
      ? [.skipsHiddenFiles, .skipsPackageDescendants]
      : [.skipsHiddenFiles, .skipsSubdirectoryDescendants]
    guard !Task.isCancelled, access(folder.path, R_OK) == 0,
      let walk = FileManager.default.enumerator(
        at: folder, includingPropertiesForKeys: [.isDirectoryKey], options: options)
    else { return nil }
    var paths: [String] = []
    while let entry = walk.nextObject() as? URL {
      guard !Task.isCancelled else { return nil }
      if isPhoto(entry), !isDirectory(entry) { paths.append(entry.path) }
    }
    return paths
  }

  /// What a folder tile counts: the photos, and how many of them are a drone's
  /// panorama when that is most of the folder.
  static func holding(in folder: URL, scope: URL, stacksPairs: Bool)
    -> (photos: Int, originals: Int?)?
  {
    photoPaths(in: folder, scope: scope).map { paths in
      let originals = paths.count { isPanoramaOriginal(($0 as NSString).lastPathComponent) }
      return (
        photoCount(of: paths, stacksPairs: stacksPairs),
        originals > 1 && originals * 2 > paths.count ? originals : nil
      )
    }
  }

  /// "PANO_0007.DNG". Phones name a stitched panorama with its date instead.
  private static func isPanoramaOriginal(_ name: String) -> Bool {
    name.wholeMatch(of: #/PANO_\d{4}\.(DNG|JPG)/#) != nil
  }

  private static func photoCount(of paths: [String], stacksPairs: Bool) -> Int {
    paths.count - (stacksPairs ? RawJpegPairing.pairs(in: paths).count : 0)
  }

  private static func refs(_ files: [URL], scope: URL, stacksPairs: Bool) async throws
    -> [AssetRef]
  {
    let links = await LivePhotoPairing.links(for: files.map(\.path)) { path in
      let url = URL(fileURLWithPath: path)
      guard let kind = LivePhotoPairing.Kind(filename: url.lastPathComponent) else { return nil }
      return await LiveContentIdentifier.read(fileAt: url, kind: kind)
    }
    try Task.checkCancellation()
    return RawJpegStacking.localRefs(
      files, scopeParentURL: scope, livePhotoLinks: links, stacksPairs: stacksPairs)
  }

  private static func isDirectory(_ url: URL) -> Bool {
    (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true
  }

  private static func isPhoto(_ url: URL) -> Bool {
    SupportedImageExtensions.all.contains(url.pathExtension.lowercased())
  }
}
