import Foundation

enum DJIFileFormat: String, Sendable {
  case dng = "DNG"
  case jpeg = "JPG"
  case mp4 = "MP4"
  case mov = "MOV"

  var isVideo: Bool { self == .mp4 || self == .mov }
}

struct DJIPhoto: Identifiable, Equatable, Sendable {
  let handle: UInt32
  let listedBytes: UInt32
  let originalPath: String?
  let format: DJIFileFormat
  init(
    id: UInt32, listedBytes: UInt32, originalPath: String? = nil, format: DJIFileFormat = .dng
  ) {
    self.handle = id
    self.listedBytes = listedBytes
    self.originalPath = originalPath
    self.format = format
  }
  var id: String { "\(storage):\(path)" }
  var storage: Int { Int(handle >> 30) }
  var stem: String {
    originalPath?.fileStem ?? String(format: "DJI_%04d", handle & 0xffff)
  }
  var path: String {
    originalPath ?? "DCIM/\((handle >> 16) & 0x3fff)MEDIA/\(stem).DNG"
  }
}

/// A panorama as the drone's list names it. The list does not tell how many
/// originals it has, only where they are.
struct DJIListedPanorama: Equatable, Sendable {
  /// "DCIM/PANORAMA/001_0437/", or nil when the finished picture's name does
  /// not tell.
  let folder: String?
  /// The picture the drone made of the originals, if it made one.
  var finished: DJIPhoto?

  /// A finished picture carries its panorama's camera folder and number.
  init(finished: DJIPhoto) {
    self.finished = finished
    folder = finished.path.wholeMatch(of: /DCIM\/DJI_(\d{3})\/DJI_\d{14}_(\d{4})_.*/)
      .map { "DCIM/PANORAMA/\($0.1)_\($0.2)/" }
  }

  /// Nil unless `path` lies in a panorama's own folder.
  init?(original path: String) {
    guard let match = path.firstMatch(of: /^DCIM\/PANORAMA\/[^\/]+\//) else { return nil }
    folder = String(match.0)
  }
}

struct DJICatalogue {
  let photos: [DJIPhoto]
  var videos: [DJIVideo] = []
  var panoramas: [DJIListedPanorama] = []
  var recordCount = 0
  // Pagination follows all records, including panoramas.
  var handles: Set<UInt32> = []
  /// Records that made no sense, and the first of them.
  var unreadCount = 0
  /// How many of those are known to be videos.
  var unreadVideos = 0
  var unreadSample: [UInt8]?
  /// How many records there are by storage, kind and ending, as "1:0.DNG".
  var kinds: [String: Int] = [:]
}

/// The two ways DJI's own app asks for the list.
enum DJIListMode: UInt8, Sendable {
  /// One picture for each interval or burst shoot.
  case album = 0x0d
  /// Every file.
  case everyFile = 0
}

enum DJIMedia {
  static func originalURL(path: String, storage: Int, format: DJIFileFormat = .dng) throws -> URL {
    let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
    let parts = trimmed.split(separator: "/", omittingEmptySubsequences: false)
    guard (0...2).contains(storage), parts.count >= 3, parts[0] == "DCIM",
      parts.allSatisfy({ !$0.isEmpty && $0 != "." && $0 != ".." }),
      trimmed.uppercased().hasSuffix(".\(format.rawValue)"),
      trimmed.unicodeScalars.allSatisfy({
        CharacterSet.alphanumerics.contains($0) || "/_.-".unicodeScalars.contains($0)
      })
    else { throw DJIFailure.message("Enter a safe DCIM path ending in .\(format.rawValue).") }
    var url = URLComponents(string: "http://192.168.2.1/v2")!
    // Explicit extension avoids /v1 selecting the JPEG from a JPEG+DNG pair.
    url.queryItems = [
      URLQueryItem(name: "storage", value: String(storage)),
      URLQueryItem(name: "path", value: trimmed),
    ]
    return url.url!
  }

  static func listQuery(sequence: UInt16, cursor: UInt32, mode: DJIListMode = .album)
    -> [UInt8]
  {
    var bytes = [UInt8].hex("4a0021100c0000000000010000002d000d0100ffffffffffffffff000100000000")
    bytes.replaceSubrange(4..<6, with: [UInt8].le16(sequence))
    bytes.replaceSubrange(10..<14, with: [UInt8].le32(cursor))
    bytes[16] = mode.rawValue
    return bytes
  }

  static func transfer(sequence: UInt16, release: Bool) -> [UInt8] {
    let size: UInt16 = release ? 14 : 15
    return [0x4a, release ? 4 : 2] + [UInt8].le16(size | 0x1000)
      + .le16(sequence) + [0, 0, 0, 0] + (release ? [1, 0, 0, 0] : [0, 0, 0, 0, 0])
  }

  static func listRejection(_ frame: DJIFrame, requestSequence: UInt16) -> UInt8? {
    guard frame.set == 0, frame.command == 0x26, frame.sequence == requestSequence,
      frame.flags & 0x80 != 0, frame.payload.count == 1, frame.payload[0] != 0
    else { return nil }
    return frame.payload[0]
  }

  static func isListResponse(_ frame: DJIFrame) -> Bool {
    frame.set == 0 && (frame.command == 0x26 || frame.command == 0x27)
  }
}

struct DJIManifest {
  struct Chunk: Equatable {
    let index: UInt32
    let final: Bool
    let count: UInt32?
    let total: UInt32?
    let bytes: [UInt8]
  }
  let sequence: UInt16
  private(set) var chunks: [UInt32: Chunk] = [:]

  mutating func accept(_ payload: [UInt8]) throws {
    guard payload.count >= 10, payload[0] == 0x4a, payload[1] == 1,
      payload.u16(4) == sequence
    else { return }
    guard Int(payload.u16(2) & 0x0fff) == payload.count else {
      throw DJIFailure.message("Malformed media-list chunk length.")
    }
    let index = payload.u32(6)
    guard index < 4096, index != 0 || payload.count >= 18 else {
      throw DJIFailure.message("Media-list chunk is larger than any known one.")
    }
    let chunk = Chunk(
      index: index, final: payload.u16(2) & 0x1000 != 0,
      count: index == 0 ? payload.u32(10) : nil,
      total: index == 0 ? payload.u32(14) : nil,
      bytes: Array(payload.dropFirst(index == 0 ? 18 : 10)))
    if let prior = chunks[index], prior != chunk {
      throw DJIFailure.message("Conflicting media-list retransmission.")
    }
    chunks[index] = chunk
  }

  var complete: Bool {
    guard let last = chunks.keys.max(), chunks[last]?.final == true else { return false }
    return chunks[0] != nil && chunks.count == Int(last) + 1
  }

  var summary: String {
    guard let last = chunks.keys.max() else { return "no part of it came" }
    let end = chunks[last]?.final == true ? "the last among them" : "the last not among them"
    let first =
      chunks[0].map { "\($0.count ?? 0) records declared" } ?? "the first not among them"
    return "\(chunks.count) of at least \(last + 1) parts came, \(first), \(end)"
  }

  func photos() throws -> [DJIPhoto] { try catalogue().photos }

  func catalogue() throws -> DJICatalogue {
    guard complete, let count = chunks[0]?.count, let total = chunks[0]?.total,
      count <= 4096, total >= 8, total <= 4 * 1024 * 1024
    else {
      throw DJIFailure.message(
        "Incomplete or unsupported media catalogue. No partial list was accepted.")
    }
    let bytes = chunks.keys.sorted().flatMap { chunks[$0]!.bytes }
    if count > 0, total == 8 + count * 518 || DJICompositeManifest.holdsRecords(bytes) {
      return try DJICompositeManifest.catalogue(bytes: bytes, count: Int(count))
    }
    guard bytes.count == Int(total) - 8 else {
      throw DJIFailure.message(
        "Media catalogue byte count does not match the drone's declaration.")
    }
    guard count > 0 else {
      guard bytes.isEmpty else { throw DJIFailure.message("Invalid empty catalogue.") }
      return DJICatalogue(photos: [])
    }
    let stride = bytes.count / Int(count)
    guard bytes.count % Int(count) == 0, (16...1024).contains(stride) else {
      throw DJIFailure.message("Unsupported media record layout.")
    }
    let offsets = Array(Swift.stride(from: 0, to: bytes.count, by: stride))
    let photos = try offsets.compactMap { offset -> DJIPhoto? in
      let id = bytes.u32(offset + 8)
      let directory = (id >> 16) & 0x3fff
      guard id >> 30 < 3, (100...999).contains(directory), id & 0xffff != 0 else {
        throw DJIFailure.message("Invalid DCF index in the media catalogue.")
      }
      return bytes.u16(offset + 12) == 0
        ? DJIPhoto(id: id, listedBytes: bytes.u32(offset + 4)) : nil
    }
    return DJICatalogue(
      photos: photos, recordCount: Int(count), handles: Set(offsets.map { bytes.u32($0 + 8) }))
  }
}

struct DJICatalogueWalk {
  let storage: Int
  let mode: DJIListMode
  private(set) var cursor: UInt32
  private var pages = 0
  private var handles: Set<UInt32> = []
  private var originals: [String: DJIPhoto] = [:]
  private var films: [String: DJIVideo] = [:]
  private(set) var panoramas: [DJIListedPanorama] = []
  var videos: [DJIVideo] { films.values.sorted { $0.path > $1.path } }
  var photos: [DJIPhoto] { originals.values.sorted { $0.path > $1.path } }

  init(storage: Int, mode: DJIListMode = .album) {
    self.storage = storage
    self.mode = mode
    cursor = UInt32(storage) << 30 | 1
  }

  mutating func accept(_ page: DJICatalogue) throws -> Bool {
    let fresh = page.handles.subtracting(handles)
    handles.formUnion(page.handles)
    for photo in page.photos { originals[photo.id] = photo }
    for video in page.videos { films[video.id] = video }
    panoramas += page.panoramas.filter { !panoramas.contains($0) }
    // APK uses no new cache additions + a short response as its positive-count
    // terminal condition. A short page containing fresh records is not the end.
    if page.recordCount == 0 || (fresh.isEmpty && page.recordCount < 45) { return true }
    // Another storage's numbers would send the drone to the wrong place.
    guard let lowest = page.handles.filter({ $0 >> 30 == storage }).min() else {
      throw DJIFailure.message("A page of the photo catalogue held nothing from this storage.")
    }
    // The pictures of a shoot may share one number and fill a page with it.
    let isStuck = mode == .everyFile && pages > 0 && lowest == cursor && lowest << 2 != 0
    let next = isStuck ? lowest - 1 : lowest
    guard pages == 0 || next < cursor else {
      throw DJIFailure.message("The normal photo catalogue did not advance. Reconnect and retry.")
    }
    cursor = next
    pages += 1
    return false
  }
}
