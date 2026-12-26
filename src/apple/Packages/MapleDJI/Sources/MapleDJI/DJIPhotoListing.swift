import Foundation

/// The drone's own list of photos and videos, and what went wrong if it is not whole.
struct DJIPhotoListing: Sendable {
  let photos: [DJIPhoto]
  var videos: [DJIVideo] = []
  var panoramas: [DJIListedPanorama] = []
  /// Shoots whose pictures each have a number of their own.
  var shoots: [DJISeries] = []
  var report = DJIListReport([], isWhole: true)
  /// The list was read to its end, and only videos in it could not be read.
  var lacksOnlyVideos = false
  var problem: DJIListReport? { report.isWhole ? nil : report }

  /// Each panorama's folder and the picture the drone made of it.
  var panoramaPlaces: [String: DJIPhoto?] {
    Dictionary(
      panoramas.compactMap { panorama in panorama.folder.map { ($0, panorama.finished) } }
    ) { $0 ?? $1 }
  }

  /// Whether no panorama can be missing from `panoramaPlaces`.
  var placesEveryPanorama: Bool {
    (report.isWhole || lacksOnlyVideos) && !panoramas.isEmpty
      && panoramas.allSatisfy { $0.folder != nil }
  }

  /// How often a page is asked for. It is sent as many packets, and one lost
  /// on the way loses it.
  static let tries = 3
  private static let mostPages = 512

  /// Every page of a storage's list. What was read before a page fails for
  /// good is kept. `page` gets the cursor and which try this is; `facts` adds
  /// what the connection knows to a problem.
  @MainActor
  static func read(
    storage: Int, mode: DJIListMode = .album,
    page: (_ cursor: UInt32, _ attempt: Int) async throws -> DJICatalogue,
    facts: () -> [String]
  ) async throws -> DJIPhotoListing {
    var walk = DJICatalogueWalk(storage: storage, mode: mode)
    var number = 0
    var unreadCount = 0
    var unreadVideos = 0
    var unreadSample: [UInt8]?
    var kinds: [String: Int] = [:]
    func listing(_ reason: String, isWhole: Bool = false) -> DJIPhotoListing {
      let place =
        "Storage \(storage), page \(number), photos read \(walk.photos.count), videos \(walk.videos.count), panoramas \(walk.panoramas.count), records unread \(unreadCount)"
      let sample = unreadSample.map { "Unread record: \(DJIListReport.masked(record: $0))" }
      return DJIPhotoListing(
        photos: walk.photos, videos: walk.videos, panoramas: walk.panoramas,
        report: DJIListReport(
          [
            "Reason: \(reason)", place,
            "Records: \(DJITrace.census(kinds.map { ($0.key, $0.value) }))",
          ] + facts() + [sample].compactMap { $0 }, isWhole: isWhole))
    }
    func read(attempt: Int = 1) async throws -> DJICatalogue {
      do { return try await page(walk.cursor, attempt) } catch let error
        where !(error is CancellationError) && attempt < tries
      {
        try Task.checkCancellation()
        return try await read(attempt: attempt + 1)
      }
    }
    do {
      while number < mostPages {
        number += 1
        let catalogue = try await read()
        unreadCount += catalogue.unreadCount
        unreadVideos += catalogue.unreadVideos
        unreadSample = unreadSample ?? catalogue.unreadSample
        kinds.merge(catalogue.kinds, uniquingKeysWith: +)
        if try walk.accept(catalogue) {
          guard unreadCount > 0 else {
            return listing("none, the list was read to its end.", isWhole: true)
          }
          var short = listing("Some records could not be read.")
          short.lacksOnlyVideos = unreadCount == unreadVideos
          return short
        }
      }
      return listing("The list never ended.")
    } catch let error where !(error is CancellationError) {
      try Task.checkCancellation()
      return listing(error.localizedDescription)
    }
  }
}

/// How reading the drone's list of photos went, for the reader to pass on. It
/// names no device, network or picture.
public struct DJIListReport: Equatable, Sendable {
  public let details: String
  /// False when the list is missing or short.
  public let isWhole: Bool

  init(_ facts: [String], isWhole: Bool = false) {
    details = facts.joined(separator: "\n")
    self.isWhole = isWhole
  }

  public var text: String {
    let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "?"
    return "Maple build \(build), drone photo list\n\(details)"
  }

  /// Both reports in one, whole only when both lists are.
  func adding(_ title: String, _ other: DJIListReport) -> DJIListReport {
    DJIListReport([details, title, other.details], isWhole: isWhole && other.isWhole)
  }

  /// Keeps the newest report where a computer the phone trusts can read it.
  func keep(in folder: URL) {
    do {
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      try Data(text.utf8).write(
        to: folder.appending(path: "last-photo-list.txt"), options: .atomic)
    } catch { djiLog.error("The photo list report was not kept: \(error.localizedDescription)") }
  }

  /// Bytes as hex, without what they tell of the pictures: digits in text are
  /// zeroed, as a file name carries the time its picture was taken, and so are
  /// letters outside the words the drone itself uses. `hiding` bytes are
  /// blanked whole.
  static func masked(_ bytes: [UInt8], hiding hidden: Range<Int> = 0..<0) -> String {
    let shortest = 6
    var shown = bytes
    for index in hidden where index < shown.count { shown[index] = 0 }
    var start = 0
    while start < bytes.count {
      let end = bytes[start...].firstIndex { !(0x20...0x7e).contains($0) } ?? bytes.count
      if end - start >= shortest {
        shown.replaceSubrange(start..<end, with: plain(bytes[start..<end]))
      }
      start = end + 1
    }
    return shown.map { String(format: "%02x", $0) }.joined()
  }

  private static let words: Set<String> = [
    "DCIM", "DJI", "PANORAMA", "PANO", "MISC", "THM", "SCR", "DNG", "JPG", "MP", "MOV", "SRT", "D",
  ]

  private static func plain(_ text: ArraySlice<UInt8>) -> [UInt8] {
    String(decoding: text, as: UTF8.self).split(
      omittingEmptySubsequences: false, whereSeparator: { !$0.isLetter }
    ).reduce(into: Array(text)) { shown, word in
      guard !words.contains(word.uppercased()) else { return }
      let start = word.startIndex.utf16Offset(in: word.base)
      for index in start..<(start + word.count) { shown[index] = 0x78 }
    }.map { (0x30...0x39).contains($0) ? 0x30 : $0 }
  }

  /// Nobody knows what a record's first four bytes hold; it may be a time.
  static func masked(record: [UInt8]) -> String { masked(record, hiding: 0..<4) }
  /// The first record, after the headers of the message.
  static func masked(pageStart: [UInt8]) -> String {
    let second = DJICompositeManifest.starts(in: pageStart).dropFirst().first ?? pageStart.count
    return masked(Array(pageStart.prefix(min(second, 256))), hiding: 18..<22)
  }
}
