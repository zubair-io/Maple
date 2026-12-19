import Foundation

/// The Browse title row's count line (#6699), computed here so the view
/// only draws it.
extension BrowseViewModel {
  /// "3 folders · 20 photos · 5 MB", "12 of 20 photos" while a filter
  /// hides some, or "No match in 20 photos" when it hides them all. Until
  /// the filter has read every photo's details, or when it couldn't, the
  /// line counts the whole folder rather than claim a result.
  public func summaryLine(shownCount reportedCount: Int) -> String {
    let total = assets.count
    let filterSettled = !gridFilterLoading && gridFilterError == nil
    let shownCount = filterSettled ? reportedCount : total
    let folders = isSelecting ? 0 : subfolders.count
    let all = Self.plural(total, "photo", "photos")
    let photos =
      shownCount == total
      ? all : shownCount == 0 ? "No match in \(all)" : "\(shownCount) of \(all)"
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
  /// the main thread, then, when the grid places photos by date, the
  /// capture date of each photo its source didn't date, a batch at a time
  /// so days fill in as they're read. A listing that changes meanwhile, or
  /// a caller that goes away, drops the rest.
  public func loadListingFileFacts() async {
    let generation = listingGeneration
    let listed = assets.compactMap { asset in
      asset.primaryURL.map {
        ListedFile(
          id: asset.id, url: $0, sidecar: asset.sidecarURL, needsDate: asset.captureDate == nil)
      }
    }
    guard !listed.isEmpty else { return }
    let read = await Task.detached(priority: .utility) { Self.fileFacts(of: listed) }.value
    guard generation == listingGeneration, !Task.isCancelled else { return }
    let dated = listingFileFacts.compactMapValues(\.captured)
    listingFileFacts = read.mapValues { $0.dated(dated[$0.id]) }
    guard arrangementNeedsDates else { return }
    let undated = listed.filter { $0.needsDate && dated[$0.id] == nil }
    for start in stride(from: 0, to: undated.count, by: Self.dateBatch) {
      let batch = Array(undated[start..<min(start + Self.dateBatch, undated.count)])
      let dates = await Task.detached(priority: .utility) { Self.captureDates(of: batch) }.value
      guard generation == listingGeneration, !Task.isCancelled else { return }
      listingFileFacts = listingFileFacts.mapValues { $0.dated(dates[$0.id]) }
    }
  }

  private static let dateBatch = 200

  private static func plural(_ n: Int, _ one: String, _ many: String) -> String {
    "\(n) \(n == 1 ? one : many)"
  }

  struct ListedFile: Sendable {
    let id: AssetRef.ID
    let url: URL
    let sidecar: URL?
    let needsDate: Bool
  }

  /// One stat per photo; a photo whose file can't be read is left out.
  private nonisolated static func fileFacts(
    of files: [ListedFile]
  ) -> [AssetRef.ID: ListingFileFacts] {
    let read = files.compactMap { file in
      (try? file.url.resourceValues(forKeys: [.fileSizeKey]).fileSize).map { bytes in
        let changed = file.sidecar.flatMap {
          try? $0.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
        }
        return (
          file.id,
          ListingFileFacts(id: file.id, bytes: Int64(bytes), changed: changed, captured: nil)
        )
      }
    }
    return Dictionary(read, uniquingKeysWith: { first, _ in first })
  }

  private nonisolated static func captureDates(of files: [ListedFile]) -> [AssetRef.ID: Date] {
    let read = files.compactMap { file in
      ImageMetadataReader.readCaptureDate(from: file.url).map { (file.id, $0) }
    }
    return Dictionary(read, uniquingKeysWith: { first, _ in first })
  }
}

/// One listed photo's size on disk, when its edits last changed, and its
/// capture date when only the file itself knew it.
public struct ListingFileFacts: Equatable, Sendable {
  public let id: AssetRef.ID
  public let bytes: Int64
  public let changed: Date?
  public let captured: Date?

  func changed(_ date: Date?) -> ListingFileFacts {
    ListingFileFacts(id: id, bytes: bytes, changed: date, captured: captured)
  }

  func dated(_ date: Date?) -> ListingFileFacts {
    date.map { ListingFileFacts(id: id, bytes: bytes, changed: changed, captured: $0) } ?? self
  }
}
