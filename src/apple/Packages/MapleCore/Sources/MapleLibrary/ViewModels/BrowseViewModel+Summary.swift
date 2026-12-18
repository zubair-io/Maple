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

  /// Reads every listed photo's file size off the main thread. A listing
  /// that changes meanwhile drops the answer.
  public func loadListingByteTotal() async {
    let generation = listingGeneration
    let urls = assets.compactMap(\.primaryURL)
    guard urls.count == assets.count, !urls.isEmpty else { return }
    let total = await Task.detached(priority: .utility) { Self.totalBytes(of: urls) }.value
    guard generation == listingGeneration else { return }
    listingByteTotal = total
  }

  private static func plural(_ n: Int, _ one: String, _ many: String) -> String {
    "\(n) \(n == 1 ? one : many)"
  }

  private nonisolated static func totalBytes(of urls: [URL]) -> Int64? {
    let sizes = urls.map { url in
      (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize).map(Int64.init)
    }
    guard sizes.allSatisfy({ $0 != nil }) else { return nil }
    return sizes.compactMap { $0 }.reduce(0, +)
  }
}
