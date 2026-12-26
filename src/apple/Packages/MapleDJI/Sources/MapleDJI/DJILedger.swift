import Foundation

/// What one drone's pictures have become on this device. It is both the record
/// of what is already here and the place an interrupted import picks up from:
/// a file is written down only once it is whole and in its folder.
struct DJILedger: Codable, Equatable {
  struct File: Codable, Equatable {
    /// The name on the drone.
    let source: String
    let name: String
    let bytes: Int64
    let sha256: String
  }

  struct Item: Codable, Equatable {
    /// A panorama's own folder inside the chosen one; nil for a photo.
    var folder: String?
    var files: [File] = []
    var isComplete = false

    func home(in chosen: URL) -> URL {
      folder.map { chosen.appending(path: $0, directoryHint: .isDirectory) } ?? chosen
    }

    /// How much of these originals an earlier attempt left in the folder.
    func bytesHere(of sources: [DJIPanoramaSource], in chosen: URL) -> Int64 {
      let home = home(in: chosen)
      return sources.reduce(0) { total, source in
        let isHere = files.contains {
          $0.source == source.name && $0.bytes == source.bytes
            && FileManager.default.fileExists(atPath: home.appending(path: $0.name).path)
        }
        return isHere ? total + source.bytes : total
      }
    }
  }

  var items: [String: Item] = [:]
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
