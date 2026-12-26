import Foundation

/// A video as the drone's list names it.
struct DJIVideo: Identifiable, Equatable, Sendable {
  let handle: UInt32
  let path: String
  /// The drone's list has room for 4 GB only, so a longer video's is asked of
  /// its file server.
  var bytes: Int64
  let seconds: Int
  /// Where the file holds a picture of itself.
  var picture: Range<Int64>?

  var id: String { "\(storage):\(path)" }
  var storage: Int { Int(handle >> 30) }
  var stem: String { path.fileStem }
  var named: Date? { DJIClock.moment(inName: stem) }

  /// The picture lies inside the file, so a size it does not fit in is one
  /// that ran over.
  var isMeasured: Bool { picture.map { $0.upperBound <= bytes } ?? false }
}

/// The pictures of one interval or burst shoot, which share a number:
/// "DJI_20260309142233_0286_D_001", "…_002" and so on.
struct DJISeries: Equatable, Sendable {
  /// The number in a name has four digits at most.
  static let mostPictures = 9999

  /// In the order they were taken; never empty.
  let photos: [DJIPhoto]

  var lead: DJIPhoto { photos[0] }
  /// "DJI_20260309142233_0286_D"
  var name: String { Self.place(of: lead.path)?.name ?? lead.stem }
  var id: String { "\(lead.storage):\(Self.place(of: lead.path)?.key ?? lead.path)" }

  struct Place: Equatable {
    /// "DCIM/DJI_001/*_0286_D": each picture may carry the time it was taken,
    /// so the time is no part of it.
    let key: String
    let name: String
    /// All of the path before the number in the shoot.
    let start: String
    let digits: String
    let ending: String
  }

  /// Nil for a picture that carries no number inside a shoot.
  static func place(of path: String) -> Place? {
    guard
      let match = path.wholeMatch(
        of: /(DCIM\/[^\/]+\/)(DJI_\d{14})(_\d{4}_[A-Z])_(\d{3,4})\.([A-Za-z]+)/)
    else { return nil }
    let (_, folder, time, number, digits, ending) = match.output
    return Place(
      key: "\(folder)*\(number)", name: "\(time)\(number)", start: "\(folder)\(time)\(number)_",
      digits: String(digits), ending: String(ending))
  }

  /// Puts the pictures of each shoot together. A picture alone in its shoot
  /// stays a photo.
  static func sort(_ photos: [DJIPhoto]) -> (single: [DJIPhoto], series: [DJISeries]) {
    let shoots = Dictionary(grouping: photos) { photo in
      place(of: photo.path).map { "\(photo.storage):\($0.key)" }
    }
    let series = shoots.filter { $0.key != nil && $0.value.count > 1 }.values
      .map { DJISeries(photos: $0.sorted { $0.order < $1.order }) }
    let grouped = Set(series.flatMap(\.photos).map(\.id))
    return (photos.filter { !grouped.contains($0.id) }, series)
  }
}

extension DJIPhoto {
  /// The same for each file the drone keeps of one shot.
  var shot: String { "\(storage):\(path.prefix { $0 != "." })" }

  /// The number inside its shoot.
  var order: Int { DJISeries.place(of: path).flatMap { Int($0.digits) } ?? 0 }
}

extension String {
  /// Without a hint, making the URL asks the disk about each path.
  var fileURL: URL { URL(filePath: self, directoryHint: .notDirectory) }

  /// The file's name without its folder and ending.
  var fileStem: String { fileURL.deletingPathExtension().lastPathComponent }
}
