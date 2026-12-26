import Foundation

/// The camera's own preview, read out of the start of each original. The
/// drone's list gives a DNG no thumbnail, and this needs no more than a short
/// read of the file itself.
actor DJIThumbnails {
  private let http: any DJIHTTP
  private var kept: [String: Data] = [:]
  private var order: [String] = []
  private var reading = 0
  /// Where the raw data starts in this camera's DNGs, after both previews.
  static let readLength = 692_224
  private static let limit = 300

  init(http: any DJIHTTP) { self.http = http }

  func known(_ item: DJIImportItem) -> Data? { kept[item.id] }

  /// JPEG data, or nil when the original holds no preview that can be read.
  func thumbnail(for item: DJIImportItem) async throws -> Data? {
    if let known = kept[item.id] { return known }
    guard let cover = item.cover else { return nil }
    while reading >= 2 { try await Task.sleep(for: .milliseconds(40)) }
    try Task.checkCancellation()
    reading += 1
    defer { reading -= 1 }
    let start = try await http.prefix(
      of: DJILibrary.url(path: cover.path, storage: item.storage), limit: Self.readLength)
    guard let picture = JPEGWalk.largestPicture(in: start) else { return nil }
    kept[item.id] = picture
    order.append(item.id)
    if order.count > Self.limit { kept[order.removeFirst()] = nil }
    return picture
  }
}
