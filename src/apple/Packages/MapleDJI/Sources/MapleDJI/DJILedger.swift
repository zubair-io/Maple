import Foundation

/// What one drone's pictures have become on this device. It is both the record
/// of what is already here and the place an interrupted import picks up from:
/// a file is written down only once it is whole and in its folder.
struct DJILedger: Codable, Equatable {
  struct File: Codable, Equatable {
    /// The name on the drone.
    let source: String
    let name: String
    /// The size the drone lists, by which the file is known again.
    let bytes: Int64
    let sha256: String
  }

  struct Item: Codable, Equatable {
    /// The own folder of a panorama or a shoot inside the chosen one; nil for
    /// a photo or a video.
    var folder: String?
    var files: [File] = []
    var isComplete = false

    func home(in chosen: URL) -> URL {
      folder.map { chosen.appending(path: $0, directoryHint: .isDirectory) } ?? chosen
    }

    /// Builds before 1436 copied a panorama without the picture the drone made
    /// of it, and a shoot the drone listed in part may have grown. A record
    /// with no files says only that the item is here.
    func holdsAll(of item: DJIImportItem) -> Bool {
      let wanted: [DJISource] =
        switch item.kind {
        case .panorama(let panorama): panorama.finished.map { [$0] } ?? []
        case .series: item.listedSources ?? []
        case .photo, .video: []
        }
      let held = Set(files.map(\.source))
      return files.isEmpty || wanted.allSatisfy { held.contains($0.name) }
    }

    /// The originals an earlier attempt left in the folder, by their name on
    /// the drone.
    func originalsHere(in chosen: URL) -> [String: Int64] {
      let home = home(in: chosen)
      let here = files.filter {
        FileManager.default.fileExists(atPath: home.appending(path: $0.name).path)
      }
      return Dictionary(here.map { ($0.source, $0.bytes) }) { $1 }
    }
  }

  func originalsHere(in chosen: URL) -> DJIOriginalsHere {
    DJIOriginalsHere(
      items: items.filter { !$1.isComplete || $1.folder != nil }.mapValues {
        $0.originalsHere(in: chosen)
      })
  }

  var items: [String: Item] = [:]
}

/// What unfinished imports already left in a folder, which needs no more room.
public struct DJIOriginalsHere: Sendable {
  var items: [String: [String: Int64]] = [:]
  /// The videos that are here in part.
  var parts: DJIParts?

  public init() {}
  init(items: [String: [String: Int64]]) { self.items = items }

  func bytesMissing(of item: DJIImportItem, sources: [DJISource]) -> Int64 {
    let here = items[item.ledgerKey] ?? [:]
    return sources.reduce(0) { missing, source in
      if here[source.name] == source.bytes { return missing }
      return missing + max(0, source.bytes - (parts?.bytesHeld(of: source, in: item) ?? 0))
    }
  }
}

/// One ledger file per drone.
struct DJILedgerStore: Sendable {
  let url: URL

  init(folder: URL, drone: String) {
    url = folder.appending(path: drone + ".json")
  }

  func read() -> DJILedger {
    guard let data = try? Data(contentsOf: url) else { return DJILedger() }
    return (try? JSONDecoder().decode(DJILedger.self, from: data)) ?? DJILedger()
  }

  func write(_ ledger: DJILedger) throws {
    try FileManager.default.createDirectory(
      at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
    try JSONEncoder().encode(ledger).write(to: url, options: .atomic)
  }
}
