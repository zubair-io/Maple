import Foundation

/// The camera's own preview, read out of the start of a file. The drone's list
/// gives a DNG no thumbnail, and this needs no more than a short read of the
/// original itself.
actor DJIThumbnails {
  private let http: any DJIHTTP
  private var kept: [String: Data] = [:]
  private var order: [String] = []
  private var reading = 0
  /// Where the raw data starts in this camera's DNGs, after both previews.
  static let readLength = 692_224
  private static let limit = 300
  /// The drone failed to answer for a small copy, so no more are asked for.
  private var skipsSmallCopies = false

  init(http: any DJIHTTP) { self.http = http }

  func known(_ item: DJIImportItem) -> Data? { kept[item.id] }

  /// JPEG data, or nil when the original holds no preview that can be read.
  func thumbnail(for item: DJIImportItem) async throws -> Data? {
    if let known = kept[item.id] { return known }
    while reading >= 2 { try await Task.sleep(for: .milliseconds(40)) }
    try Task.checkCancellation()
    reading += 1
    defer { reading -= 1 }
    if case .video(let video) = item.kind { return try await picture(in: video) }
    let paths = item.previewPaths
    for path in paths where path == paths.last || !skipsSmallCopies {
      let start: Data
      do {
        start = try await http.prefix(
          of: DJILibrary.url(path: path, storage: item.storage), limit: Self.readLength)
      } catch let failure as DJIFailure where path != paths.last {
        djiLog.info("No small copy: \(failure.localizedDescription, privacy: .public)")
        skipsSmallCopies = true
        continue
      }
      guard let picture = JPEGWalk.largestPicture(in: start) else { continue }
      return keep(picture, for: item.id)
    }
    return nil
  }

  /// Takes the picture out of an original that was copied, for an item the
  /// drone gave none of.
  func readCopy(_ file: URL, of item: DJIImportItem) {
    guard kept[item.id] == nil else { return }
    var place = 0..<Int64(Self.readLength)
    if case .video(let video) = item.kind {
      guard let picture = video.picture else { return }
      place = picture
    }
    guard let handle = try? FileHandle(forReadingFrom: file) else { return }
    defer { try? handle.close() }
    try? handle.seek(toOffset: UInt64(place.lowerBound))
    guard let bytes = try? handle.read(upToCount: place.count),
      let picture = JPEGWalk.largestPicture(in: bytes)
    else { return }
    _ = keep(picture, for: item.id)
  }

  /// The drone's list tells where a video holds its own picture.
  private func picture(in video: DJIVideo) async throws -> Data? {
    guard let place = video.picture else { return nil }
    let bytes = try await http.read(
      DJILibrary.url(path: video.path, storage: video.storage), from: place.lowerBound,
      limit: place.count)
    return JPEGWalk.largestPicture(in: bytes).map { keep($0, for: video.id) }
  }

  private func keep(_ picture: Data, for id: DJIImportItem.ID) -> Data {
    kept[id] = picture
    order.append(id)
    if order.count > Self.limit { kept[order.removeFirst()] = nil }
    return picture
  }
}
