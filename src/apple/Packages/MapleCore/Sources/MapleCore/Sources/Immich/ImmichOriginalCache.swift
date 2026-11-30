import Foundation

/// Downloaded Immich originals, so a 200 MB RAW crosses the network once.
/// Keyed by server, asset id and Immich's checksum: a replaced original gets a
/// new file. Least recently opened files go first once the cap is passed.
public actor ImmichOriginalCache {
  public static let shared = ImmichOriginalCache(
    root: FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("ImmichOriginals", isDirectory: true),
    capacityBytes: 8 * 1024 * 1024 * 1024)

  private let root: URL
  private let capacityBytes: Int64
  private var downloads: [URL: Task<URL, Error>] = [:]

  public init(root: URL, capacityBytes: Int64) {
    self.root = root
    self.capacityBytes = capacityBytes
  }

  public func fileURL(server: URL, asset: ImmichAsset) -> URL {
    let checksum = Data(base64Encoded: asset.checksum).map(Self.hex) ?? Self.safeName(asset.checksum)
    let ext = asset.fileExtension.isEmpty ? "" : "." + asset.fileExtension
    return root
      .appendingPathComponent(Self.safeName(server.absoluteString), isDirectory: true)
      .appendingPathComponent("\(asset.id)-\(checksum)\(ext)")
  }

  /// The cached original, downloading it first when needed. Concurrent callers share one download.
  public func original(
    server: URL, asset: ImmichAsset, client: ImmichClient,
    progress: @escaping @Sendable (Int64, Int64?) -> Void = { _, _ in }
  ) async throws -> URL {
    let destination = fileURL(server: server, asset: asset)
    if FileManager.default.fileExists(atPath: destination.path) {
      touch(destination)
      return destination
    }
    if let running = downloads[destination] { return try await running.value }
    let partial = destination.appendingPathExtension("partial")
    let task = Task {
      try await client.downloadOriginal(id: asset.id, to: partial, progress: progress)
      try FileManager.default.moveItem(at: partial, to: destination)
      return destination
    }
    downloads[destination] = task
    defer { downloads[destination] = nil }
    let downloaded = try await task.value
    evict(keeping: downloaded)
    return downloaded
  }

  private func touch(_ url: URL) {
    try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: url.path)
  }

  private func evict(keeping kept: URL) {
    let keys: [URLResourceKey] = [.fileSizeKey, .contentModificationDateKey, .isRegularFileKey]
    let files =
      FileManager.default.enumerator(at: root, includingPropertiesForKeys: keys)?
      .compactMap { $0 as? URL }
      .compactMap { url -> (url: URL, size: Int64, used: Date)? in
        guard let values = try? url.resourceValues(forKeys: Set(keys)), values.isRegularFile == true,
          url.pathExtension != "partial"
        else { return nil }
        return (url, Int64(values.fileSize ?? 0), values.contentModificationDate ?? .distantPast)
      } ?? []
    let total = files.reduce(Int64(0)) { $0 + $1.size }
    _ = files.filter { $0.url != kept }.sorted { $0.used < $1.used }
      .reduce(total) { remaining, file in
        guard remaining > capacityBytes else { return remaining }
        try? FileManager.default.removeItem(at: file.url)
        return remaining - file.size
      }
  }

  private static func hex(_ data: Data) -> String {
    data.map { String(format: "%02x", $0) }.joined()
  }

  private static func safeName(_ text: String) -> String {
    String(text.map { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "." ? $0 : "_" })
  }
}
