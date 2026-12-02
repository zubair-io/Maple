import Foundation

/// The thumbhash table an earlier build kept per server: the hash each Immich
/// listing showed, which is the hash any cached thumbnail was fetched under.
/// It is read once, to give those cached thumbnails their change token, and
/// then removed; the token beside each thumbnail replaces it.
struct ImmichRecordedThumbhashes: Sendable {
  static let defaultRoot = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
    .appendingPathComponent("ImmichThumbhashes", isDirectory: true)

  let fileURL: URL

  init(root: URL = ImmichRecordedThumbhashes.defaultRoot, server: URL) {
    fileURL = root.appendingPathComponent(
      MapleThumbCacheKey.sha256Prefix16(server.absoluteString) + ".json")
  }

  var recorded: [String: String]? {
    (try? Data(contentsOf: fileURL))
      .flatMap { try? JSONDecoder().decode([String: String].self, from: $0) }
  }

  func retire() {
    try? FileManager.default.removeItem(at: fileURL)
  }
}
