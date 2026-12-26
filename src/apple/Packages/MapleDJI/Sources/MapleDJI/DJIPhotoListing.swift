import Foundation

/// The drone's own list of photos, and what went wrong if it is not whole.
struct DJIPhotoListing: Sendable {
  let photos: [DJIPhoto]
  var problem: DJIListProblem?

  /// How often a page is asked for. It is sent as many packets, and one lost
  /// on the way loses it.
  static let tries = 3
  private static let mostPages = 512

  /// Every page of a storage's list. What was read before a page fails for
  /// good is kept. `page` gets the cursor and which try this is; `facts` adds
  /// what the connection knows to a problem.
  @MainActor
  static func read(
    storage: Int, page: (_ cursor: UInt32, _ attempt: Int) async throws -> DJICatalogue,
    facts: () -> [String]
  ) async throws -> DJIPhotoListing {
    var walk = DJICatalogueWalk(storage: storage)
    var number = 0
    var unreadCount = 0
    var unreadSample: [UInt8]?
    func partial(_ reason: String) -> DJIPhotoListing {
      let place =
        "Storage \(storage), page \(number), photos read \(walk.photos.count), records unread \(unreadCount)"
      let sample = unreadSample.map { "Unread record: \(DJIListProblem.masked(record: $0))" }
      return DJIPhotoListing(
        photos: walk.photos,
        problem: DJIListProblem(
          ["Reason: \(reason)", place] + facts() + [sample].compactMap { $0 }))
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
        unreadSample = unreadSample ?? catalogue.unreadSample
        if try walk.accept(catalogue) {
          return unreadCount == 0
            ? DJIPhotoListing(photos: walk.photos) : partial("Some records could not be read.")
        }
      }
      return partial("The list never ended.")
    } catch let error where !(error is CancellationError) {
      try Task.checkCancellation()
      return partial(error.localizedDescription)
    }
  }
}

/// Why the drone's list of photos is missing or short, for the reader to pass
/// on. It names no device, network or picture.
public struct DJIListProblem: Equatable, Sendable {
  public let details: String

  init(_ facts: [String]) { details = facts.joined(separator: "\n") }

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
  /// The same bytes of the first record, after the headers of the message.
  static func masked(pageStart: [UInt8]) -> String { masked(pageStart, hiding: 18..<22) }
}
