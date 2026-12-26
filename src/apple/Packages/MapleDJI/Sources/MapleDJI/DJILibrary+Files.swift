import Foundation

/// What the drone's list leaves open about videos and shoots, asked of its
/// file server.
extension DJILibrary {
  /// Numbers in a row with no picture after which a shoot has no more.
  private static let shootRun = 8

  /// The photos and shoots the list names. A photo with no time in its name
  /// takes its file's.
  func photoItems(of list: DJIPhotoListing, storage: Int, clock: TimeInterval) async throws
    -> [DJIImportItem]
  {
    let grouped = Set(list.shoots.flatMap(\.photos).map(\.id))
    let (single, series) = DJISeries.sort(list.photos.filter { !grouped.contains($0.id) })
    var items = (series + list.shoots).map {
      DJIImportItem(kind: .series($0), captured: $0.lead.named)
    }
    for photo in single {
      let captured = try await captured(photo.named, path: photo.path, storage, clock)
      items.append(DJIImportItem(kind: .photo(photo), captured: captured))
    }
    return items
  }

  func videoItems(of list: DJIPhotoListing, storage: Int, clock: TimeInterval) async throws
    -> [DJIImportItem]
  {
    var items: [DJIImportItem] = []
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

  /// The list's size starts over at 4 GB and nothing in it tells, so each
  /// video is measured. Nil when nothing gives it a size.
  private func measured(_ video: DJIVideo) async throws -> DJIVideo? {
    let file = try await answered { try await self.head(video.path, storage: video.storage) }
    guard let bytes = file?.bytes else { return video.bytes > 0 ? video : nil }
    var video = video
    video.bytes = bytes
    return video
  }

  /// Every photo in `list` and `every`, with each shoot followed by name to its
  /// last picture, so one the drone lists in part still comes whole, and the
  /// videos only `every` has.
  func shoots(in list: DJIPhotoListing, and every: DJIPhotoListing) async throws
    -> DJIPhotoListing
  {
    // One shot can be named twice, as its DNG and its JPEG, and the whole
    // picture of a panorama is not a photo of its own.
    let panoramas = list.panoramas.compactMap(\.finished)
    var names = Set((list.photos + panoramas).map(\.shot))
    let videos = Set(list.videos.map(\.id))
    let added = every.photos.sorted { $0.format == .dng && $1.format != .dng }
      .filter { names.insert($0.shot).inserted }
    var photos = list.photos + added
    let shoots = Dictionary(grouping: photos.filter { DJISeries.place(of: $0.path) != nil }) {
      "\($0.storage):\(DJISeries.place(of: $0.path)?.key ?? "")"
    }
    for shoot in shoots.values { photos += try await rest(of: shoot) }
    return DJIPhotoListing(
      photos: photos, videos: every.videos.filter { !videos.contains($0.id) },
      panoramas: list.panoramas,
      // What a short album lacks need not belong to a shoot.
      shoots: list.report.isWhole ? DJISeries.runs(leads: list.photos, others: added) : [],
      report: list.report.adding("Every file:", every.report))
  }

  /// The pictures after the last known one that share all of its name but the
  /// number.
  private func rest(of shoot: [DJIPhoto]) async throws -> [DJIPhoto] {
    guard let last = shoot.max(by: { $0.order < $1.order }),
      let place = DJISeries.place(of: last.path)
    else { return [] }
    var found: [DJIPhoto] = []
    var number = last.order
    while number < DJISeries.mostPictures {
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
    return found
  }
}
