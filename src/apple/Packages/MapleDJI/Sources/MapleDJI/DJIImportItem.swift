import Foundation

public struct DJIPanoramaFolder: Equatable, Sendable {
  let storage: Int
  /// "DCIM/PANORAMA/001_0437/"
  let path: String
  /// The first original, which names the panorama's day and thumbnail.
  let first: DJIPanoramaSource?
  /// The whole picture the drone made of the originals, if it made one. It
  /// lies among the camera's photos: "DCIM/DJI_001/DJI_<time>_0437_D.JPG".
  var finished: DJIPanoramaSource?
  let fileDate: Date?

  var name: String { URL(fileURLWithPath: path).lastPathComponent }
}

struct DJIPanoramaSource: Equatable, Sendable {
  let path: String
  let bytes: Int64
  /// False for the picture the drone made of a panorama's originals.
  var isOriginal = true

  var name: String { URL(fileURLWithPath: path).lastPathComponent }
  var format: DJIPhotoFormat { path.hasSuffix(".JPG") ? .jpeg : .dng }
}

/// One photo, or one panorama with all its originals.
public struct DJIImportItem: Identifiable, Equatable, Sendable {
  enum Kind: Equatable, Sendable {
    case photo(DJIPhoto)
    case panorama(DJIPanoramaFolder)
  }

  let kind: Kind
  /// The drone's own clock when it was taken, written as if it were UTC.
  /// Format it in UTC.
  public let captured: Date?

  public var id: String {
    switch kind {
    case .photo(let photo): photo.id
    case .panorama(let folder): "\(folder.storage):\(folder.path)"
    }
  }

  public var name: String {
    switch kind {
    case .photo(let photo): photo.stem
    case .panorama(let folder): folder.name
    }
  }

  public var isPanorama: Bool {
    if case .panorama = kind { true } else { false }
  }

  var hasFinishedPicture: Bool {
    if case .panorama(let folder) = kind { folder.finished != nil } else { false }
  }

  var storage: Int {
    switch kind {
    case .photo(let photo): photo.storage
    case .panorama(let folder): folder.storage
    }
  }

  /// Where a picture of the item may be had, best first. DJI's cameras keep a
  /// small copy of each photo as a .SCR file; whether this one hands out a
  /// panorama's is not certain, so its first original comes after.
  var previewPaths: [String] {
    guard case .panorama(let folder) = kind else { return cover.map { [$0.path] } ?? [] }
    let small = folder.finished.map { finished in
      let stem = finished.path.dropFirst("DCIM/".count).dropLast(".JPG".count)
      return ["SCR", "scr"].map { "MISC/THM/\(stem).\($0)" }
    }
    return (small ?? []) + (folder.first.map { [$0.path] } ?? [])
  }

  /// The photo itself, or the first original of a panorama.
  var cover: DJIPanoramaSource? {
    switch kind {
    case .photo(let photo): DJIPanoramaSource(path: photo.path, bytes: Int64(photo.listedBytes))
    case .panorama(let folder): folder.first
    }
  }

  /// Names the same picture across connections. The drone reuses its folder
  /// and file numbers after a format, so what carries no time in its name also
  /// carries when it was written.
  var ledgerKey: String {
    switch kind {
    case .photo(let photo):
      photo.named == nil
        ? "photo:\(photo.id):\(photo.listedBytes):\(Int(captured?.timeIntervalSince1970 ?? 0))"
        : "photo:\(photo.id):\(photo.listedBytes)"
    case .panorama(let folder):
      "panorama:\(folder.storage):\(folder.name):\(folder.first?.bytes ?? 0):\(Int(folder.fileDate?.timeIntervalSince1970 ?? 0))"
    }
  }
}

extension DJIPhoto {
  /// "DJI_20260309142233_0001_D" names the moment on the drone's clock.
  var named: Date? {
    stem.firstMatch(of: /_(20\d{12})_/).flatMap { DJIClock.moment(String($0.1)) }
  }
}

/// Times on the drone's own clock, as "20260309142233" and as if in UTC.
enum DJIClock {
  static func moment(_ digits: String) -> Date? { formatter.date(from: digits) }
  static func digits(_ moment: Date) -> String { formatter.string(from: moment) }

  /// The first time written in an original's start, which is when it was taken.
  static func moment(inStartOf original: Data) -> Date? {
    String(data: original, encoding: .isoLatin1)?
      .firstMatch(of: /20\d\d:\d\d:\d\d \d\d:\d\d:\d\d/)
      .flatMap { moment($0.output.filter(\.isNumber)) }
  }

  private static var formatter: DateFormatter {
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.timeZone = .gmt
    formatter.dateFormat = "yyyyMMddHHmmss"
    formatter.isLenient = false
    return formatter
  }
}
