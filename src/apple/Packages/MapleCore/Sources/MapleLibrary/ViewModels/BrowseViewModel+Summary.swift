import Foundation

/// The Browse title row's count line (#6699), computed here so the view
/// only draws it.
extension BrowseViewModel {
  /// "3 folders · 20 photos · 5 MB", or "12 of 20 photos" while a filter
  /// hides some.
  public func summaryLine(shownCount: Int) -> String {
    let total = assets.count
    let folders = isSelecting ? 0 : subfolders.count
    let photos =
      shownCount == total
      ? Self.plural(total, "photo", "photos")
      : "\(shownCount) of \(Self.plural(total, "photo", "photos"))"
    let size = listingByteTotal.map {
      ByteCountFormatter.string(fromByteCount: $0, countStyle: .file)
    }
    let parts: [String?] = [
      folders > 0 ? Self.plural(folders, "folder", "folders") : nil,
      total > 0 || folders == 0 ? photos : nil,
      total > 0 && shownCount == total ? size : nil,
    ]
    return parts.compactMap { $0 }.joined(separator: " · ")
  }

  /// The listing's photos' total file size; nil until every photo's size
  /// is known, or when any photo has no local file.
  public var listingByteTotal: Int64? {
    guard !assets.isEmpty, listingFileFacts.count == assets.count else { return nil }
    return listingFileFacts.values.reduce(0) { $0 + $1.bytes }
  }

  /// Reads every listed photo's file size and its sidecar's change time off
  /// the main thread, and the capture date of any photo whose source didn't
  /// know it. A listing that changes meanwhile drops the answer.
  public func loadListingFileFacts() async {
    let generation = listingGeneration
    let files = assets.compactMap { asset in
      asset.primaryURL.map {
        ListedFile(
          id: asset.id, url: $0, sidecar: asset.sidecarURL, needsDate: asset.captureDate == nil)
      }
    }
    guard files.count == assets.count, !files.isEmpty else { return }
    let facts = await Task.detached(priority: .utility) { Self.fileFacts(of: files) }.value
    guard generation == listingGeneration, let facts else { return }
    listingFileFacts = facts
  }

  private static func plural(_ n: Int, _ one: String, _ many: String) -> String {
    "\(n) \(n == 1 ? one : many)"
  }

  struct ListedFile: Sendable {
    let id: AssetRef.ID
    let url: URL
    let sidecar: URL?
    let needsDate: Bool
  }

  private nonisolated static func fileFacts(
    of files: [ListedFile]
  ) -> [AssetRef.ID: ListingFileFacts]? {
    let read = files.map { file in
      (try? file.url.resourceValues(forKeys: [.fileSizeKey]).fileSize).map { bytes in
        let changed = file.sidecar.flatMap {
          try? $0.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
        }
        let captured = file.needsDate ? ImageMetadataReader.readCaptureDate(from: file.url) : nil
        return (
          file.id, ListingFileFacts(bytes: Int64(bytes), changed: changed, captured: captured)
        )
      }
    }
    guard read.allSatisfy({ $0 != nil }) else { return nil }
    return Dictionary(read.compactMap { $0 }, uniquingKeysWith: { first, _ in first })
  }
}

/// One listed photo's size on disk, when its edits last changed, and its
/// capture date when only the file itself knew it.
public struct ListingFileFacts: Equatable, Sendable {
  public let bytes: Int64
  public let changed: Date?
  public let captured: Date?
}
