import Foundation

/// What the drone's list leaves open about videos and shoots, asked of its
/// file server.
extension DJILibrary {
  /// Numbers in a row with no picture after which a shoot has no more.
  private static let shootRun = 8

  /// The videos and photos the list names. A photo with no time in its name
  /// takes its file's.
  func items(of list: DJIPhotoListing, storage: Int, clock: TimeInterval) async throws
    -> [DJIImportItem]
  {
    let (single, series) = DJISeries.sort(list.photos)
    var items = series.map { DJIImportItem(kind: .series($0), captured: $0.lead.named) }
    for photo in single {
      let captured = try await captured(photo.named, path: photo.path, storage, clock)
      items.append(DJIImportItem(kind: .photo(photo), captured: captured))
    }
    for video in list.videos {
      guard let video = try await measured(video) else { continue }
      let captured = try await captured(video.named, path: video.path, storage, clock)
      items.append(DJIImportItem(kind: .video(video), captured: captured))
    }
    return items
  }

  private func captured(
    _ named: Date?, path: String, _ storage: Int, _ clock: TimeInterval
  ) async throws -> Date? {
    if let named { return named }
    return try await answered { try await self.head(path, storage: storage) }?.date?
      .addingTimeInterval(clock)
  }

  /// Nil when neither the list nor the file server gives the video a size.
  private func measured(_ video: DJIVideo) async throws -> DJIVideo? {
    if video.isMeasured { return video }
    let file = try await answered { try await self.head(video.path, storage: video.storage) }
    guard let bytes = file?.bytes else { return video.bytes > 0 ? video : nil }
    var video = video
    video.bytes = bytes
    return video
  }

  /// Everything in `list` and `every`, with each shoot followed by name to its
  /// last picture, so one the drone lists in part still comes whole.
  func shoots(in list: DJIPhotoListing, and every: DJIPhotoListing) async throws
    -> DJIPhotoListing
  {
    let names = Set(list.photos.map(\.id))
    let videos = Set(list.videos.map(\.id))
    var photos = list.photos + every.photos.filter { !names.contains($0.id) }
    let shoots = Dictionary(grouping: photos.filter { DJISeries.place(of: $0.path) != nil }) {
      "\($0.storage):\(DJISeries.place(of: $0.path)?.key ?? "")"
    }
    for shoot in shoots.values { photos += try await rest(of: shoot) }
    return DJIPhotoListing(
      photos: photos, videos: list.videos + every.videos.filter { !videos.contains($0.id) },
      panoramas: list.panoramas,
      report: list.report.adding("Every file:", every.report))
  }

  /// The pictures after the last known one that share all of its name but the
  /// number.
  private func rest(of shoot: [DJIPhoto]) async throws -> [DJIPhoto] {
    guard let last = shoot.max(by: { $0.path < $1.path }),
      let place = DJISeries.place(of: last.path), var number = Int(place.digits)
    else { return [] }
    var found: [DJIPhoto] = []
    while true {
      try Task.checkCancellation()
      let paths = (1...Self.shootRun).map {
        "\(place.start)\(String(format: "%0\(place.digits.count)d", number + $0)).\(place.ending)"
      }
      let files = try await answered { try await self.scan(paths, storage: last.storage) } ?? []
      found += files.compactMap { file in
        file.bytes.map {
          DJIPhoto(
            id: last.handle, listedBytes: UInt32(clamping: $0), originalPath: file.path,
            format: last.format)
        }
      }
      guard !files.isEmpty else { return found }
      number += Self.shootRun
    }
  }
}
