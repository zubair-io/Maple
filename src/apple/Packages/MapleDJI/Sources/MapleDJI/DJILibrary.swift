import Foundation

/// How far the panoramas have got. Those the drone's list names are looked up
/// one by one. Without them every folder name its layout allows is asked for in
/// turn.
public struct DJIScanProgress: Equatable, Sendable {
  static let cameraNames = 1000
  static let captureNames = 10_000

  /// "001" for each DCIM/DJI_001 folder found.
  var cameras: [String] = []
  public internal(set) var checked = 0
  /// How many panoramas the drone's list names; nil while every folder is
  /// searched instead.
  public internal(set) var listed: Int?

  public init() {}

  public var total: Int {
    listed ?? (Self.cameraNames + max(cameras.count, 1) * Self.captureNames)
  }
  public var isComplete: Bool {
    if let listed { return checked >= listed }
    return checked >= Self.cameraNames
      && checked >= Self.cameraNames + cameras.count * Self.captureNames
  }
}

public enum DJIDiscovery: Sendable {
  /// The photos and videos, in one go and before any panorama, with how the
  /// reading went. A shoot may still be there by one picture only.
  case photos([DJIImportItem], DJIListReport)
  /// The same with every shoot whole.
  case everyFile([DJIImportItem], DJIListReport)
  /// The drone's list of photos could not be read; panoramas still can.
  case photosUnavailable(DJIListReport)
  /// A panorama, or only its finished picture when its originals are gone.
  case panorama(DJIImportItem)
  case progress(DJIScanProgress)
}

/// Reads what is on the drone over its file server.
actor DJILibrary {
  private let http: any DJIHTTP
  private static let block = 100
  /// Numbers in a row with no file after which a panorama has no more. Its
  /// originals are numbered from 1; the largest panorama has a few dozen.
  static let clearRun = 500

  init(http: any DJIHTTP) { self.http = http }

  /// Photos and videos first, then the panoramas they name, then what
  /// `everyFile` adds, then each panorama that has to be searched for.
  /// `progress` picks up a search that was stopped.
  nonisolated func discover(
    storage: Int, from progress: DJIScanProgress = DJIScanProgress(),
    photos: @escaping @MainActor @Sendable () async throws -> DJIPhotoListing,
    everyFile: (@MainActor @Sendable () async throws -> DJIPhotoListing)? = nil
  ) -> AsyncThrowingStream<DJIDiscovery, any Error> {
    AsyncThrowingStream { stream in
      let task = Task {
        do {
          try await self.discover(
            storage: storage, from: progress, photos: photos, everyFile: everyFile
          ) { stream.yield($0) }
          stream.finish()
        } catch { stream.finish(throwing: error) }
      }
      stream.onTermination = { _ in task.cancel() }
    }
  }

  /// Whether the drone's file server can be reached from this Wi-Fi.
  func answers() async throws -> Bool {
    do {
      _ = try await http.head(Self.url(path: "DCIM/", storage: 1))
      return true
    } catch DJIFailure.connectionLost { return false }
  }

  private func discover(
    storage: Int, from start: DJIScanProgress,
    photos: @MainActor @Sendable () async throws -> DJIPhotoListing,
    everyFile: (@MainActor @Sendable () async throws -> DJIPhotoListing)?,
    found: @Sendable (DJIDiscovery) -> Void
  ) async throws {
    // Asking the internal storage for its list comes before any file request, as
    // that is the order a Mavic 4 Pro is known to answer in (#5877). A slot may
    // hold no card, and then its list is not worth waiting for.
    let isInternal = storage == DJIDroneSession.Storage.internal.rawValue
    if !isInternal { try await requireStorage(storage) }
    let list = try await photos()
    if isInternal { try await requireStorage(storage) }
    let clock = try await clockOffset(of: list.photos)
    if let problem = list.problem, list.photos.isEmpty, list.videos.isEmpty {
      found(.photosUnavailable(problem))
    } else {
      let photos = try await photoItems(of: list, storage: storage, clock: clock)
      // Measuring videos can take a while, and the connection can go in it.
      if !photos.isEmpty, list.videos.contains(where: { !$0.isMeasured }) {
        found(.photos(photos, list.report))
      }
      let videos = try await videoItems(of: list, storage: storage, clock: clock)
      found(.photos(photos + videos, list.report))
    }
    let places = list.panoramaPlaces
    if !places.isEmpty {
      try await lookUp(places, storage: storage, from: start, clock: clock, found: found)
    }
    // After the panoramas, as a drone that refuses this list takes long to.
    if let everyFile, !(list.photos.isEmpty && list.videos.isEmpty && list.problem != nil) {
      try Task.checkCancellation()
      let whole = try await shoots(in: list, and: everyFile())
      let items =
        try await photoItems(of: whole, storage: storage, clock: clock)
        + videoItems(of: whole, storage: storage, clock: clock)
      found(.everyFile(items, whole.report))
    }
    if !list.placesEveryPanorama {
      try await search(storage: storage, from: start, clock: clock, found: found)
    }
    guard try await head("DCIM/", storage: storage) != nil else { throw DJIFailure.connectionLost }
  }

  private func lookUp(
    _ places: [String: DJIPhoto?], storage: Int, from start: DJIScanProgress, clock: TimeInterval,
    found: @Sendable (DJIDiscovery) -> Void
  ) async throws {
    var progress = start.listed == places.count ? start : DJIScanProgress()
    progress.listed = places.count
    found(.progress(progress))
    for (folder, finished) in places.sorted(by: { $0.key > $1.key }).dropFirst(progress.checked) {
      try Task.checkCancellation()
      let panorama = try await listed(folder, finished: finished, storage: storage, clock: clock)
      if let panorama { found(.panorama(panorama)) }
      progress.checked += 1
      found(.progress(progress))
    }
  }

  /// The panorama in `folder`, or its finished picture when the originals are
  /// gone.
  private func listed(
    _ folder: String, finished: DJIPhoto?, storage: Int, clock: TimeInterval
  ) async throws -> DJIImportItem? {
    if try await head(folder, storage: storage) != nil {
      let item = try await panorama(at: folder, finished: finished, storage: storage, clock: clock)
      guard finished != nil, item.cover == nil, case .panorama(let place) = item.kind else {
        return item
      }
      if try await answered({ try await self.sources(in: place) }) != nil { return item }
    }
    guard let finished,
      let file = try await answered({ try await self.head(finished.path, storage: storage) }),
      let bytes = file.bytes
    else { return nil }
    let picture = DJIPhoto(
      id: finished.handle, listedBytes: UInt32(clamping: bytes), originalPath: finished.path,
      format: finished.format)
    return DJIImportItem(
      kind: .photo(picture), captured: picture.named ?? file.date?.addingTimeInterval(clock))
  }

  private func search(
    storage: Int, from start: DJIScanProgress, clock: TimeInterval,
    found: @Sendable (DJIDiscovery) -> Void
  ) async throws {
    var progress = start.listed == nil ? start : DJIScanProgress()
    found(.progress(progress))
    while !progress.isComplete {
      try Task.checkCancellation()
      if progress.checked < DJIScanProgress.cameraNames {
        let numbers = progress.checked..<(progress.checked + Self.block)
        let folders = try await scan(
          numbers.map { String(format: "DCIM/DJI_%03d/", $0) }, storage: storage)
        progress.cameras += folders.map { String($0.path.dropFirst(9).prefix(3)) }
      } else {
        let position = progress.checked - DJIScanProgress.cameraNames
        let camera = progress.cameras[position / DJIScanProgress.captureNames]
        let first = position % DJIScanProgress.captureNames
        let folders = try await scan(
          (first..<(first + Self.block)).map {
            "DCIM/PANORAMA/\(camera)_\(String(format: "%04d", $0))/"
          }, storage: storage)
        for folder in folders {
          found(.panorama(try await panorama(at: folder.path, storage: storage, clock: clock)))
        }
      }
      progress.checked += Self.block
      found(.progress(progress))
    }
  }

  private func requireStorage(_ storage: Int) async throws {
    guard try await head("DCIM/", storage: storage) != nil else { throw DJIFailure.noStorage }
  }

  /// Every original of a panorama, its DNGs or its JPEGs when the drone was
  /// set to keep only those, and then its finished picture.
  func sources(in folder: DJIPanoramaFolder) async throws -> [DJISource] {
    guard try await head(folder.path, storage: folder.storage) != nil else {
      throw DJIFailure.message("Panorama \(folder.name) is no longer on the drone.")
    }
    for ending in ["DNG", "JPG"] {
      let files = try await numbered(ending, in: folder)
      if !files.isEmpty { return files + (folder.finished.map { [$0] } ?? []) }
    }
    throw DJIFailure.message("Panorama \(folder.name) has no originals on the drone.")
  }

  private func numbered(_ ending: String, in folder: DJIPanoramaFolder) async throws
    -> [DJISource]
  {
    var found: [DJISource] = []
    var last = 0
    var next = 1
    while next < 10_000, next - last <= Self.clearRun {
      let numbers = next..<min(next + Self.block, 10_000)
      let files = try await scan(
        numbers.map { folder.path + String(format: "PANO_%04d.\(ending)", $0) },
        storage: folder.storage)
      found += files.compactMap { file in
        file.bytes.map { DJISource(path: file.path, bytes: $0) }
      }
      if !files.isEmpty { last = numbers.upperBound - 1 }
      next = numbers.upperBound
    }
    return found
  }

  /// `finished` is the drone's own word on the picture it made, if it gave any.
  private func panorama(
    at path: String, finished listed: DJIPhoto? = nil, storage: Int, clock: TimeInterval
  ) async throws -> DJIImportItem {
    let raw = try await head(path + "PANO_0001.DNG", storage: storage)
    let file =
      if let raw { raw } else { try await head(path + "PANO_0001.JPG", storage: storage) }
    let first = file.flatMap { file in
      file.bytes.map { DJISource(path: file.path, bytes: $0) }
    }
    let start: Data? =
      if let first {
        try await answered {
          let url = try Self.url(path: first.path, storage: storage)
          return try await self.again {
            try await self.http.prefix(of: url, limit: Self.exifLength)
          }
        }
      } else { nil }
    let taken = start.flatMap(DJIClock.moment(inStartOf:))
    let finished: DJISource? =
      if let listed {
        try await answered { try await self.head(listed.path, storage: storage) }
          .flatMap { file in
            file.bytes.map { DJISource(path: file.path, bytes: $0, isOriginal: false) }
          }
      } else if let taken {
        try await answered {
          try await self.finishedPicture(of: path, taken: taken, storage: storage)
        }
      } else { nil }
    return DJIImportItem(
      kind: .panorama(
        DJIPanoramaFolder(
          storage: storage, path: path, first: first, finished: finished, fileDate: file?.date)),
      captured: taken ?? file?.date?.addingTimeInterval(clock))
  }

  /// Enough of an original to hold the time it was taken.
  private static let exifLength = 16_384

  /// The finished picture carries the panorama's number and the second its
  /// first original was taken. Seconds either side are asked for as well, as
  /// the two are not written at the same moment.
  private func finishedPicture(of path: String, taken: Date, storage: Int) async throws
    -> DJISource?
  {
    let parts = URL(fileURLWithPath: path).lastPathComponent.split(separator: "_")
    guard parts.count == 2 else { return nil }
    let seconds = [0, 1, -1, 2, -2, 3, -3]
    let paths = seconds.map {
      let time = DJIClock.digits(taken.addingTimeInterval(TimeInterval($0)))
      return "DCIM/DJI_\(parts[0])/DJI_\(time)_\(parts[1])_D.JPG"
    }
    let files = try await scan(paths, storage: storage)
    return paths.lazy.compactMap { path in files.first { $0.path == path } }.first
      .flatMap { file in
        file.bytes.map { DJISource(path: file.path, bytes: $0, isOriginal: false) }
      }
  }

  /// Nil when the drone answers in a way that is no use. A lost connection
  /// still ends the search.
  func answered<T: Sendable>(_ request: () async throws -> T?) async throws -> T? {
    do { return try await request() } catch let failure as DJIFailure
      where failure != .connectionLost
    { return nil }
  }

  /// What to add to the server's file dates to get the drone's clock, read off
  /// one photo that has both. Without one the dates stand as the drone gives
  /// them.
  private func clockOffset(of photos: [DJIPhoto]) async throws -> TimeInterval {
    guard let photo = photos.first(where: { $0.named != nil }), let named = photo.named,
      let filed = try await answered({
        try await self.head(photo.path, storage: photo.storage)
      })?.date
    else { return 0 }
    let quarter: TimeInterval = 15 * 60
    let offset = (named.timeIntervalSince(filed) / quarter).rounded() * quarter
    return abs(offset) <= 14 * 3600 ? offset : 0
  }

  func scan(_ paths: [String], storage: Int) async throws -> [Entry] {
    try await withThrowingTaskGroup(of: Entry?.self) { group in
      var waiting = paths.makeIterator()
      var results: [Entry] = []
      func ask() -> Bool {
        guard let path = waiting.next() else { return false }
        group.addTask { try await self.head(path, storage: storage) }
        return true
      }
      for _ in 0..<4 where !ask() { break }
      while let result = try await group.next() {
        if let result { results.append(result) }
        _ = ask()
      }
      return results.sorted { $0.path < $1.path }
    }
  }

  /// One lost answer is not yet a lost drone.
  private func again<T: Sendable>(_ request: () async throws -> T) async throws -> T {
    do { return try await request() } catch DJIFailure.connectionLost {
      try Task.checkCancellation()
      return try await request()
    }
  }

  /// Nil when the drone says there is no such file.
  func head(_ path: String, storage: Int) async throws -> Entry? {
    let url = try Self.url(path: path, storage: storage)
    let response = try await again { try await self.http.head(url) }
    return try Self.classify(response, path: path, storage: storage)
  }
}

extension DJILibrary {
  struct Entry: Sendable {
    let path: String
    let bytes: Int64?
    let date: Date?
  }

  static func url(path: String, storage: Int) throws -> URL {
    guard (0...2).contains(storage), path.hasPrefix("DCIM/") || path.hasPrefix("MISC/THM/"),
      !path.contains("//"),
      path.split(separator: "/").allSatisfy({ $0 != "." && $0 != ".." }),
      path.utf8.allSatisfy({
        (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0)
          || [0x2f, 0x5f, 0x2d, 0x2e].contains($0)
      })
    else { throw DJIFailure.message("Invalid drone storage path.") }
    var components = URLComponents(string: "http://192.168.2.1/v2")!
    components.queryItems = [
      URLQueryItem(name: "storage", value: String(storage)), .init(name: "path", value: path),
    ]
    return components.url!
  }

  static func classify(_ response: HTTPURLResponse, path: String, storage: Int) throws -> Entry? {
    if response.statusCode == 404 { return nil }
    if path.hasSuffix("/"), response.statusCode == 301 {
      guard let location = response.value(forHTTPHeaderField: "Location"),
        let redirect = URLComponents(string: location), redirect.scheme == "http",
        redirect.host == "192.168.2.1", redirect.port == nil,
        redirect.user == nil, redirect.password == nil, redirect.path == "/v2/",
        redirect.queryItems?.count == 2,
        redirect.queryItems?.filter({ $0.name == "storage" }).map(\.value) == [String(storage)],
        redirect.queryItems?.filter({ $0.name == "path" }).map(\.value) == [path]
      else { throw DJIFailure.message("The drone answered in a way Maple does not know.") }
      return Entry(path: path, bytes: nil, date: nil)
    }
    let mediaType = response.value(forHTTPHeaderField: "Content-Type")?
      .split(separator: ";").first?.trimmingCharacters(in: .whitespaces).lowercased()
    let validType =
      mediaType == "application/octet-stream"
      || (path.hasSuffix(".JPG") && mediaType == "image/jpeg")
      || (DJISource(path: path, bytes: 0).format.isVideo && mediaType?.hasPrefix("video/") == true)
    guard !path.hasSuffix("/"), response.statusCode == 200,
      let length = response.value(forHTTPHeaderField: "Content-Length"),
      let bytes = Int64(length), bytes > 0,
      validType
    else {
      throw DJIFailure.message(
        "The drone stopped answering (HTTP \(response.statusCode)). Try again.")
    }
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.timeZone = TimeZone(secondsFromGMT: 0)
    formatter.dateFormat = "EEE, dd MMM yyyy HH:mm:ss zzz"
    let date = response.value(forHTTPHeaderField: "Last-Modified").flatMap(formatter.date(from:))
    return Entry(path: path, bytes: bytes, date: date)
  }
}
