import CryptoKit
import Foundation

/// The parts of videos that have come so far. A video can take minutes, so
/// one that was cut off goes on from where it was. The system may clear them.
struct DJIParts: Sendable {
  private let folder: URL

  /// Two drones name their files alike.
  init(folder: URL, drone: String) {
    self.folder = folder.appending(path: drone, directoryHint: .isDirectory)
  }

  func url(of source: DJISource, in item: DJIImportItem) -> URL {
    let hash = SHA256.hash(data: Data("\(item.ledgerKey)/\(source.path)".utf8))
    return folder.appending(path: hash.map { String(format: "%02x", $0) }.joined())
  }

  func bytesHeld(of source: DJISource, in item: DJIImportItem) -> Int64 {
    guard source.format.isVideo else { return 0 }
    let attributes = try? FileManager.default.attributesOfItem(
      atPath: url(of: source, in: item).path)
    return (attributes?[.size] as? NSNumber)?.int64Value ?? 0
  }

  /// Drops what no copy will go on with.
  func keepOnly(_ plans: [DJIImportPlan]) throws {
    let files = FileManager.default
    try files.createDirectory(at: folder, withIntermediateDirectories: true)
    let wanted = Set(
      plans.flatMap { plan in
        plan.sources.map { url(of: $0, in: plan.item).lastPathComponent }
      })
    for name in try files.contentsOfDirectory(atPath: folder.path) where !wanted.contains(name) {
      try files.removeItem(at: folder.appending(path: name))
    }
  }
}
