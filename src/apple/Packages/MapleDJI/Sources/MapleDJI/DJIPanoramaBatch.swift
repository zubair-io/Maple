import Foundation

public struct DJIPanoramaBatchReceipt: Sendable {
  public let directory: URL
  public let files: Int
  public let bytes: Int64
  public let emptyFolders: Int
}

struct DJIPanoramaBatchProgress: Sendable {
  let directory: URL
  let status: String
  let done: Int64
  let total: Int64
  let completedFiles: Int
}

actor DJIPanoramaBatch {
  private let library = DJIPanoramaLibrary()
  private let transfer = DJIOriginalTransfer()

  func download(
    items: [DJIImportItem], name: String,
    progress: @escaping @MainActor @Sendable (DJIPanoramaBatchProgress) -> Void
  ) async throws -> DJIPanoramaBatchReceipt {
    let label = name.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !label.isEmpty, label != ".", label != "..", label.utf8.count <= 120,
      !label.contains("/"), !label.contains("\\"),
      label.unicodeScalars.allSatisfy({ !CharacterSet.controlCharacters.contains($0) }),
      !items.isEmpty, Set(items.map(\.id)).count == items.count
    else { throw ProbeFailure.message("Enter a folder name and select at least one item.") }
    let base = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("DJI Imports", isDirectory: true)
    // Unique destination prevents replacing any earlier import or original.
    let destination = base.appendingPathComponent(
      "\(label)-\(UUID().uuidString.prefix(8))", isDirectory: true)
    try FileManager.default.createDirectory(at: destination, withIntermediateDirectories: true)
    let report = destination.appendingPathComponent("Maple-import-manifest.json")
    var manifest = Manifest(status: "partial", selectedItems: items.count, files: [])
    try save(manifest, to: report)
    var emptyFolders = 0
    do {
      for (folderIndex, item) in items.enumerated() {
        try Task.checkCancellation()
        let completedFiles = manifest.files.count
        let files: [DJIPanoramaSource]
        let storage: Int
        let groupName: String
        switch item {
        case .panorama(let folder):
          storage = folder.storage
          groupName = folder.name
          files = try await library.sources(in: folder) { done, total in
            progress(
              DJIPanoramaBatchProgress(
                directory: destination,
                status: "Checking originals in item \(folderIndex + 1) of \(items.count)…",
                done: Int64(done), total: Int64(total), completedFiles: completedFiles))
          }
        case .photo(let photo, _):
          storage = photo.storage
          groupName = "Photos"
          files = [DJIPanoramaSource(path: photo.path, bytes: Int64(photo.listedBytes))]
        }
        if files.isEmpty {
          emptyFolders += 1
          continue
        }
        let groupDirectory = destination.appendingPathComponent(groupName, isDirectory: true)
        try FileManager.default.createDirectory(
          at: groupDirectory, withIntermediateDirectories: true)
        for (fileIndex, source) in files.enumerated() {
          try Task.checkCancellation()
          let finished = manifest.files.count
          let receipt = try await transfer.download(
            path: source.path, storage: storage, directory: groupDirectory,
            listedBytes: UInt32(exactly: source.bytes)
          ) { done, total in
            progress(
              DJIPanoramaBatchProgress(
                directory: destination,
                status:
                  "Item \(folderIndex + 1)/\(items.count) · DNG \(fileIndex + 1)/\(files.count)",
                done: done, total: total, completedFiles: finished))
          }
          guard receipt.bytes == source.bytes else {
            throw ProbeFailure.message("The downloaded original changed size during import.")
          }
          let target = groupDirectory.appendingPathComponent(
            URL(fileURLWithPath: source.path).lastPathComponent)
          try FileManager.default.moveItem(at: receipt.url, to: target)
          manifest.files.append(
            Entry(
              folder: groupName, name: target.lastPathComponent, bytes: receipt.bytes,
              sha256: receipt.sha256, width: receipt.width, height: receipt.height))
          try save(manifest, to: report)
        }
      }
      try Task.checkCancellation()
      manifest.status = "complete"
      manifest.emptyFolders = emptyFolders
      try save(manifest, to: report)
      return DJIPanoramaBatchReceipt(
        directory: destination, files: manifest.files.count,
        bytes: manifest.files.reduce(0) { $0 + $1.bytes }, emptyFolders: emptyFolders)
    } catch {
      manifest.status = "incomplete"
      try? save(manifest, to: report)
      throw error
    }
  }

  private struct Entry: Codable {
    let folder: String
    let name: String
    let bytes: Int64
    let sha256: String
    let width: Int
    let height: Int
  }
  private struct Manifest: Codable {
    var status: String
    let selectedItems: Int
    var files: [Entry]
    var emptyFolders: Int = 0
  }
  private func save(_ manifest: Manifest, to url: URL) throws {
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
    try encoder.encode(manifest).write(to: url, options: .atomic)
  }
}
