import Foundation

/// Remembers the thumbhash each Immich listing showed, per server, and names the
/// photos whose cached thumbnail is out of date: Immich changes the hash when it
/// re-renders a thumbnail, for example after an edit there (#6259).
struct ImmichThumbnailFreshness: Sendable {
  static let defaultRoot = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
    .appendingPathComponent("ImmichThumbhashes", isDirectory: true)

  let fileURL: URL

  init(root: URL = ImmichThumbnailFreshness.defaultRoot, server: URL) {
    fileURL = root.appendingPathComponent(
      MapleThumbCacheKey.sha256Prefix16(server.absoluteString) + ".json")
  }

  func staleAssetIDs(listed: [String: String]) -> [String] {
    let known =
      (try? Data(contentsOf: fileURL))
      .flatMap { try? JSONDecoder().decode([String: String].self, from: $0) } ?? [:]
    let merged = known.merging(listed) { _, current in current }
    guard merged != known else { return [] }
    try? FileManager.default.createDirectory(
      at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    try? JSONEncoder().encode(merged).write(to: fileURL, options: .atomic)
    return listed.keys.filter { id in known[id].map { $0 != listed[id] } ?? false }.sorted()
  }
}
