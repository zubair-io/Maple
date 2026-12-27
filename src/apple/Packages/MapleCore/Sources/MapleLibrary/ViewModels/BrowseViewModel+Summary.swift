import Foundation
import os

/// The folder head's count line (#6699), computed here so the view
/// only draws it.
extension BrowseViewModel {
  /// "20 photos · 995 MB · 7–8 Mar", "7 of 20 photos · 491 MB" while a filter hides
  /// some, "No match in 20 photos" when it hides them all, or, for a folder
  /// of folders, "3 folders · 29 photos inside". Until the filter has read
  /// every photo's details, or when it couldn't, the line counts the whole
  /// folder rather than claim a result.
  public func summaryLine(shown reported: [AssetRef]) -> String {
    let total = assets.count
    guard total > 0 else { return foldersLine }
    let filterSettled = !gridFilterLoading && gridFilterError == nil
    let shown = filterSettled ? reported : assets
    let all = Self.plural(total, "photo", "photos")
    guard !shown.isEmpty else { return "No match in \(all)" }
    let size = byteTotal(of: shown).map {
      ByteCountFormatter.string(fromByteCount: $0, countStyle: .file)
    }
    return [shown.count == total ? all : "\(shown.count) of \(all)", size, dates(of: shown)]
      .compactMap { $0 }.joined(separator: " · ")
  }

  private var foldersLine: String {
    guard !subfolders.isEmpty else { return "" }
    let folders = Self.plural(subfolders.count, "folder", "folders")
    let inside = photosInsideCount.flatMap { $0 > 0 ? $0 : nil }
    return inside.map { "\(folders) · \(Self.plural($0, "photo", "photos")) inside" } ?? folders
  }

  /// The days `photos` were taken on; nil until each one's date is known, and
  /// for a Photos library, which lists only the pages loaded so far.
  private func dates(of photos: [AssetRef]) -> String? {
    guard arrangesGrid else { return nil }
    let known = photos.compactMap { $0.captureDate ?? listingFileFacts[$0.id]?.captured }
    guard known.count == photos.count, let first = known.min(), let last = known.max() else {
      return nil
    }
    return Self.dateRange(from: first, to: last)
  }

  /// "7–8 Mar" as `locale` writes it, with years only when they differ. Read
  /// in UTC, like the days (`dayKey`).
  static func dateRange(from first: Date, to last: Date, locale: Locale = .current) -> String {
    let utc = TimeZone(identifier: "UTC") ?? .current
    let calendar = Calendar(identifier: .gregorian)
    let formatter = DateIntervalFormatter()
    formatter.locale = locale
    formatter.timeZone = utc
    let years = [first, last].map { calendar.dateComponents(in: utc, from: $0).year }
    formatter.dateTemplate = years[0] == years[1] ? "MMMd" : "yMMMd"
    return formatter.string(from: first, to: last)
  }

  /// `photos`' total file size; nil until each one's size is known, or when
  /// any has no local file.
  private func byteTotal(of photos: [AssetRef]) -> Int64? {
    guard listingFileFacts.count == assets.count else { return nil }
    return photos.reduce(0) { $0 + (listingFileFacts[$1.id]?.bytes ?? 0) }
  }

  /// Reads every listed photo's file size and its sidecar's change time off
  /// the main thread, then the flags the edited ones carry, then each photo's
  /// header once: for its shape when the grid `drawsShapes`, else only for a
  /// capture date the arrangement needs and its source didn't give. A listing
  /// that changes meanwhile, or a caller that goes away, drops the rest.
  public func loadListingFileFacts(drawsShapes: Bool = true) async {
    let generation = listingGeneration
    let isComplete = assets.allSatisfy { $0.primaryURL != nil }
    let listed = assets.compactMap { asset in
      asset.primaryURL.map { ListedFile(id: asset.id, url: $0, sidecar: asset.sidecarURL) }
    }
    guard !listed.isEmpty else { return }
    let read = try? await FileReads.run(listed[0].url, qos: .utility) { Self.fileFacts(of: listed) }
    guard let read, generation == listingGeneration, !Task.isCancelled else { return }
    let known = listingFileFacts
    listingFileFacts = read.mapValues { fact in
      known[fact.id].map { fact.keepingHeader(of: $0) } ?? fact
    }
    guard arrangesGrid else { return }
    let paths = Set(listed.map(\.url.path))
    knownAspects = knownAspects.filter { paths.contains($0.key) }
    await readFlags(of: listed, generation: generation, isComplete: isComplete)
    guard generation == listingGeneration, !Task.isCancelled else { return }
    let undated = Set(assets.filter { $0.captureDate == nil }.map(\.id))
    let unread = listed.filter {
      known[$0.id]?.aspect == nil
        && (drawsShapes || (arrangementNeedsDates && undated.contains($0.id)))
    }
    var start = 0
    var size = Self.firstScreen
    while start < unread.count {
      let batch = Array(unread[start..<min(start + size, unread.count)])
      let headers = await Self.headers(of: batch)
      guard let headers, generation == listingGeneration, !Task.isCancelled else { return }
      for file in batch { knownAspects[file.url.path] = headers[file.id]?.aspect }
      listingFileFacts = listingFileFacts.mapValues { headers[$0.id].map($0.headed) ?? $0 }
      start += size
      size *= Self.batchGrowth
    }
  }

  /// The flags that days count as picks: only photos with a sidecar can have
  /// one, so nothing else is opened.
  private func readFlags(of listed: [ListedFile], generation: UInt64, isComplete: Bool) async {
    let edited = listed.filter { listingFileFacts[$0.id]?.changed != nil }
    let read = await Self.offMain {
      var culling: [AssetRef.ID: CullingState] = [:]
      for file in edited {
        guard !Task.isCancelled else { return culling }
        culling[file.id] = try? await XMPSidecarStore(rawURL: file.url).loadIfPresent()?.1
      }
      return culling
    }
    guard generation == listingGeneration, !Task.isCancelled else { return }
    listingFileFacts = listingFileFacts.mapValues { $0.culled(read[$0.id]) }
    listingCullingRead = isComplete
  }

  /// Runs `work` off the main actor and passes a cancel on to it.
  static func offMain<T: Sendable>(_ work: @escaping @Sendable () async -> T) async -> T {
    let task = Task.detached(priority: .utility, operation: work)
    return await withTaskCancellationHandler {
      await task.value
    } onCancel: {
      task.cancel()
    }
  }

  /// Read on its own, so the photos first on screen take their shape at once;
  /// each later batch is larger, so a big folder is laid out again only a few
  /// times.
  private static let firstScreen = 60
  private static let batchGrowth = 4

  /// `asset`'s width over its height; square until its header is read. A
  /// folder listed again keeps the shapes it had while it is read anew.
  func aspect(of asset: AssetRef) -> CGFloat {
    listingFileFacts[asset.id]?.aspect ?? asset.primaryURL.flatMap { knownAspects[$0.path] } ?? 1
  }

  static func plural(_ n: Int, _ one: String, _ many: String) -> String {
    "\(n) \(n == 1 ? one : many)"
  }

  struct ListedFile: Sendable {
    let id: AssetRef.ID
    let url: URL
    let sidecar: URL?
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

  /// Nil when cancelled or when the folder has stopped answering.
  private nonisolated static func headers(
    of files: [ListedFile]
  ) async -> [AssetRef.ID: (captured: Date?, aspect: CGFloat)]? {
    let isCancelled = OSAllocatedUnfairLock(initialState: false)
    return await withTaskCancellationHandler {
      try? await FileReads.run(files[0].url, qos: .utility) {
        // A header a cloud provider still has is read once the file arrives
        // and the folder is listed again; reading it now would wait for the
        // download.
        let read = files.prefix { _ in !isCancelled.withLock { $0 } }
          .filter { FileArrival.isOnDevice($0.url) }
          .map { file in
            let header = ImageMetadataReader.readGridHeader(from: file.url)
            return (file.id, (captured: header.captured, aspect: header.aspect ?? 1))
          }
        return Dictionary(read, uniquingKeysWith: { first, _ in first })
      }
    } onCancel: {
      isCancelled.withLock { $0 = true }
    }
  }
}

/// One listed photo's size on disk, when its edits last changed, and what
/// its own header said: its capture date and its width over its height.
public struct ListingFileFacts: Equatable, Sendable {
  public let id: AssetRef.ID
  public let bytes: Int64
  public let changed: Date?
  public private(set) var captured: Date?
  /// Nil until the header is read.
  public private(set) var aspect: CGFloat?
  /// Its sidecar's rating and flag; nil without one, or until it is read.
  private(set) var culling: CullingState?

  init(id: AssetRef.ID, bytes: Int64, changed: Date?, captured: Date?) {
    self.id = id
    self.bytes = bytes
    self.changed = changed
    self.captured = captured
  }

  func changed(_ date: Date?) -> ListingFileFacts {
    ListingFileFacts(id: id, bytes: bytes, changed: date, captured: captured)
      .keepingHeader(of: self)
  }

  func headed(captured: Date?, aspect: CGFloat?) -> ListingFileFacts {
    var copy = self
    (copy.captured, copy.aspect) = (captured, aspect)
    return copy
  }

  func culled(_ culling: CullingState?) -> ListingFileFacts {
    var copy = self
    copy.culling = culling
    return copy
  }

  func keepingHeader(of old: ListingFileFacts) -> ListingFileFacts {
    headed(captured: old.captured, aspect: old.aspect).culled(old.culling)
  }
}
