import Foundation

public struct DJIPanoramaFolder: Equatable, Sendable {
  let storage: Int
  /// "DCIM/PANORAMA/001_0437/"
  let path: String
  /// The first original, which names the panorama's day and thumbnail.
  let first: DJIPanoramaSource?
  let fileDate: Date?

  var name: String { URL(fileURLWithPath: path).lastPathComponent }
}

struct DJIPanoramaSource: Equatable, Sendable {
  let path: String
  let bytes: Int64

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

  var storage: Int {
    switch kind {
    case .photo(let photo): photo.storage
    case .panorama(let folder): folder.storage
    }
  }

  /// The file whose embedded preview stands for the item.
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
    guard let digits = stem.firstMatch(of: /_(20\d{12})_/)?.1 else { return nil }
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.timeZone = .gmt
    formatter.dateFormat = "yyyyMMddHHmmss"
    formatter.isLenient = false
    return formatter.date(from: String(digits))
  }
}
