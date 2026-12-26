import Foundation

/// The room left where originals go, and where videos wait until all of them
/// is here. The two may be on different disks. Nil when it can't be told.
public struct DJIRoom: Equatable, Sendable {
  public let folder: Int64?
  let parts: Int64?
  /// On one disk a finished video only changes its name; on two it takes all
  /// of its room in the folder, however much of it already waits.
  let isOneDisk: Bool

  /// What copying takes when there is less than that; nil when it fits. A file
  /// is checked beside the others before it takes its place, a video piece by
  /// piece.
  func shortage(
    for wanted: [(item: DJIImportItem, sources: [DJISource])], besides here: DJIOriginalsHere
  ) -> Int64? {
    let placed = DJIOriginalsHere(items: here.items)
    let missing = wanted.flatMap { item, sources in
      sources.map {
        (
          bytes: here.bytesMissing(of: item, sources: [$0]),
          inFolder: (isOneDisk ? here : placed).bytesMissing(of: item, sources: [$0]),
          isVideo: $0.format.isVideo
        )
      }
    }
    let piece = { (bytes: Int64) in min(bytes, DJIOriginalTransfer.pieceBytes) }
    let beside = missing.map { $0.isVideo ? piece($0.bytes) : $0.bytes }.max() ?? 0
    let needed = missing.reduce(0) { $0 + $1.inFolder } + beside
    if let folder, folder < needed { return needed }
    let film = missing.filter(\.isVideo).map { $0.bytes + piece($0.bytes) }.max() ?? 0
    if let parts, parts < film { return film }
    return nil
  }
}
