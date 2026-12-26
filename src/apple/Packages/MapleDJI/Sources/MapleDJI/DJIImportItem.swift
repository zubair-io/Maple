import Foundation

public struct DJIPanoramaFolder: Equatable, Sendable {
  let storage: Int
  /// "DCIM/PANORAMA/001_0437/"
  let path: String
  /// The first original, which names the panorama's day and thumbnail.
  let first: DJISource?
  /// The whole picture the drone made of the originals, if it made one. It
  /// lies among the camera's photos: "DCIM/DJI_001/DJI_<time>_0437_D.JPG".
  var finished: DJISource?
  let fileDate: Date?

  var name: String { URL(fileURLWithPath: path).lastPathComponent }
}

struct DJISource: Equatable, Sendable {
  let path: String
  let bytes: Int64
  /// False for the picture the drone made of a panorama's originals.
  var isOriginal = true

  var name: String { path.fileURL.lastPathComponent }
  var format: DJIFileFormat {
    DJIFileFormat(rawValue: path.fileURL.pathExtension.uppercased()) ?? .dng
  }
}

/// One photo or video, or one panorama or shoot with all its originals.
public struct DJIImportItem: Identifiable, Equatable, Sendable {
  enum Kind: Equatable, Sendable {
    case photo(DJIPhoto)
    case panorama(DJIPanoramaFolder)
    case video(DJIVideo)
    case series(DJISeries)
  }

  let kind: Kind
  /// The drone's own clock when it was taken, written as if it were UTC.
  /// Format it in UTC.
  public let captured: Date?

  public var id: String {
    switch kind {
    case .photo(let photo): photo.id
    case .panorama(let folder): "\(folder.storage):\(folder.path)"
    case .video(let video): video.id
    case .series(let series): series.id
    }
  }

  public var name: String {
    switch kind {
    case .photo(let photo): photo.stem
    case .panorama(let folder): folder.name
    case .video(let video): video.stem
    case .series(let series): series.name
    }
  }

  public var isPanorama: Bool {
    if case .panorama = kind { true } else { false }
  }

  /// The pictures of one interval or burst shoot.
  public var isSeries: Bool { shots != nil }

  /// One picture of a shoot whose others are not known yet.
  public var isPartOfShoot: Bool {
    if case .photo(let photo) = kind { DJISeries.place(of: photo.path) != nil } else { false }
  }

  /// How many pictures a shoot has.
  public var shots: Int? {
    if case .series(let series) = kind { series.photos.count } else { nil }
  }

  public var isVideo: Bool { seconds != nil }

  /// How long a video plays.
  public var seconds: Int? {
    if case .video(let video) = kind { video.seconds } else { nil }
  }

  /// The size of its originals; nil for a panorama, whose drone lists none.
  public var bytes: Int64? { listedSources.map { $0.reduce(0) { $0 + $1.bytes } } }

  /// It has more than one original, and so gets a folder of its own.
  var hasOwnFolder: Bool { isPanorama || isSeries }

  /// The originals the drone's list names; nil for a panorama, whose own
  /// folder has to be read.
  var listedSources: [DJISource]? {
    switch kind {
    case .panorama: nil
    case .series(let series):
      series.photos.map { DJISource(path: $0.path, bytes: Int64($0.listedBytes)) }
    case .photo, .video: cover.map { [$0] }
    }
  }

  /// The single photos a shoot takes the place of.
  var shotIDs: Set<ID> {
    if case .series(let series) = kind { Set(series.photos.map(\.id)) } else { [] }
  }

  var hasFinishedPicture: Bool {
    if case .panorama(let folder) = kind { folder.finished != nil } else { false }
  }

  var storage: Int {
    switch kind {
    case .photo(let photo): photo.storage
    case .panorama(let folder): folder.storage
    case .video(let video): video.storage
    case .series(let series): series.lead.storage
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

  /// The photo or video itself, or the first original of the others.
  var cover: DJISource? {
    switch kind {
    case .photo(let photo): DJISource(path: photo.path, bytes: Int64(photo.listedBytes))
    case .panorama(let folder): folder.first
    case .video(let video): DJISource(path: video.path, bytes: video.bytes)
    case .series(let series):
      DJISource(path: series.lead.path, bytes: Int64(series.lead.listedBytes))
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
    case .video(let video):
      "video:\(video.id):\(video.bytes):\(Int(captured?.timeIntervalSince1970 ?? 0))"
    case .series(let series):
      "series:\(series.id):\(Int(captured?.timeIntervalSince1970 ?? 0))"
    }
  }
}

extension DJIPhoto {
  /// "DJI_20260309142233_0001_D" names the moment on the drone's clock.
  var named: Date? { DJIClock.moment(inName: stem) }
}

/// Times on the drone's own clock, as "20260309142233" and as if in UTC.
enum DJIClock {
  static func moment(_ digits: String) -> Date? { formatter.date(from: digits) }
  static func digits(_ moment: Date) -> String { formatter.string(from: moment) }

  static func moment(inName stem: String) -> Date? {
    stem.firstMatch(of: /_(20\d{12})_/).flatMap { moment(String($0.1)) }
  }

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
