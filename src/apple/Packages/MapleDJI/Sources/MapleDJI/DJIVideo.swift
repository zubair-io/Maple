import Foundation

/// A video as the drone's list names it.
struct DJIVideo: Identifiable, Equatable, Sendable {
  let handle: UInt32
  let path: String
  /// The drone's list starts over at 4 GB, so this is asked of its file server.
  var bytes: Int64
  let seconds: Int
  /// Where the file holds a picture of itself.
  var picture: Range<Int64>?

  var id: String { "\(storage):\(path)" }
  var storage: Int { Int(handle >> 30) }
  var stem: String { path.fileStem }
  var named: Date? { DJIClock.moment(inName: stem) }
}

/// The pictures of one interval, burst or bracketed shoot. They share a number,
/// "DJI_20260309142233_0286_D_001", "…_002" and so on, or follow one another by
/// number, "DJI_20260309142233_0286_D", "…_0287_D".
struct DJISeries: Equatable, Sendable {
  /// The number in a name has four digits at most.
  static let mostPictures = 9999

  /// In the order they were taken; never empty.
  let photos: [DJIPhoto]

  var lead: DJIPhoto { photos[0] }
  /// "DJI_20260309142233_0286_D"
  var name: String { Self.place(of: lead.path)?.name ?? lead.stem }
  var id: String { "\(lead.storage):\(Self.place(of: lead.path)?.key ?? "\(lead.path)*")" }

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

extension DJISeries {
  /// The longest a drone waits between two pictures of an interval shoot.
  private static let longestInterval: TimeInterval = 60

  /// Puts pictures the drone left out of its album beside the one that stands
  /// for them there. They lie next to it by number and time.
  static func runs(leads: [DJIPhoto], others: [DJIPhoto]) -> [DJISeries] {
    struct Spot: Hashable {
      let folder: String
      let number: Int
      func moved(_ by: Int) -> Spot { Spot(folder: folder, number: number + by) }
    }
    func spots(_ photos: [DJIPhoto]) -> [Spot: DJIPhoto] {
      Dictionary(
        photos.compactMap { photo in
          photo.path.wholeMatch(of: /(DCIM\/[^\/]+\/)DJI_\d{14}_(\d{4})_[A-Z]\.[A-Za-z]+/).map {
            (Spot(folder: "\(photo.storage):\($0.1)", number: Int($0.2) ?? 0), photo)
          }
        }
      ) { first, _ in first }
    }
    func gap(_ one: DJIPhoto, _ other: DJIPhoto?) -> TimeInterval? {
      guard let one = one.named, let other = other?.named else { return nil }
      let gap = abs(one.timeIntervalSince(other))
      return gap <= longestInterval + 1 ? gap : nil
    }
    let known = spots(leads)
    let left = spots(others)
    var shoots: [Spot: [DJIPhoto]] = [:]
    let starts = left.filter { spot, photo in gap(photo, left[spot.moved(-1)]) == nil }
    for (start, first) in starts {
      var run = [first]
      var end = start
      while let next = left[end.moved(1)], gap(run[run.count - 1], next) != nil {
        run.append(next)
        end = end.moved(1)
      }
      // The drone shows the last picture of such a shoot in its album.
      if gap(run[run.count - 1], known[end.moved(1)]) != nil {
        shoots[end.moved(1), default: []] += run
      } else if gap(first, known[start.moved(-1)]) != nil {
        shoots[start.moved(-1), default: []] += run
      }
    }
    return shoots.compactMap { spot, photos in
      known[spot].map { lead in DJISeries(photos: (photos + [lead]).sorted { $0.path < $1.path }) }
    }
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
