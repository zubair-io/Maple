import Foundation

/// A session-owned file for the path-only Auto Profile FFI (#3357).
/// Remote bytes are staged once, off the main actor; concurrent CPU/GPU/export
/// callers share the same task. No user file or sidecar is written here.
actor RawRenderSource {
  private let originalAsset: AssetRef?
  private var pending: Task<StagedFile, Error>?
  // Cleanup belongs to one file object. The actor requests immediate cleanup;
  // a task completing after teardown uses the same idempotent operation (#4065).
  private var stagedFile: StagedFile?
  private var stagedFileIsShared = false

  init(asset: AssetRef? = nil) { originalAsset = asset }

  func url(for asset: AssetRef) async throws -> URL {
    do {
      return try await stage(asset)
    } catch let error where error.isCancellation && !Task.isCancelled {
      // The staging task is detached, so a cancellation here came from the
      // download itself, not from this caller. One retry recovers the
      // editor instead of leaving a blank canvas (#5735).
      return try await stage(asset)
    }
  }

  private func stage(_ asset: AssetRef) async throws -> URL {
    // The bound asset carries the source's original provider. The editor's
    // public asset wraps that provider through this staging actor; using the
    // wrapper here would recursively wait for our own pending task.
    let asset = originalAsset ?? asset
    if let url = asset.primaryURL { return url }
    try Task.checkCancellation()
    if let pending { return try await awaitStaging(pending).url }
    guard let provider = asset.bytesProvider else { throw RenderError.pipelineFailed }
    let recentKey = RecentStagedOriginals.key(for: asset)
    let task = Task.detached(priority: .userInitiated) {
      if let recentKey, let recent = RecentStagedOriginals.shared.file(for: recentKey) {
        return recent
      }
      let bytes = try await provider()
      try Task.checkCancellation()
      let file = try StagedFile(extensionHint: asset.hintExtension)
      try bytes.write(to: file.url, options: .atomic)
      if let recentKey { RecentStagedOriginals.shared.remember(file, for: recentKey) }
      return file
    }
    pending = task
    let file = try await awaitStaging(task)
    stagedFile = file
    stagedFileIsShared = recentKey != nil
    return file.url
  }

  /// A failed staging is forgotten by whichever waiter sees it first, so a
  /// retry starts a fresh download instead of rejoining the failed one.
  private func awaitStaging(_ task: Task<StagedFile, Error>) async throws -> StagedFile {
    do {
      return try await task.value
    } catch {
      if pending == task { pending = nil }
      throw error
    }
  }

  /// Returns the staged file URL if already available or actively staging,
  /// without initiating a new remote fetch.
  func stagedURLIfAvailable(for asset: AssetRef) async -> URL? {
    let asset = originalAsset ?? asset
    if let url = asset.primaryURL { return url }
    guard let pending else { return nil }
    return try? await pending.value.url
  }

  /// Metadata, decode and profile fitting share one download and one staged
  /// file. Mapping avoids retaining an additional full-RAW Data cache across
  /// the session; consumers release their mapping when their work completes.
  func bytes(for asset: AssetRef) async throws -> Data {
    let url = try await url(for: asset)
    try Task.checkCancellation()
    return try Data(contentsOf: url, options: .mappedIfSafe)
  }

  deinit {
    pending?.cancel()
    // A shared copy may also be held by a later session; its last reference removes it.
    if !stagedFileIsShared { stagedFile?.remove() }
  }

  /// The last few remote originals stay staged after their session closes, so
  /// flipping back to a photo just left on a cloud or SMB folder does not
  /// download it again (A63). An evicted copy is removed once no session holds
  /// it.
  final class RecentStagedOriginals: @unchecked Sendable {
    static let shared = RecentStagedOriginals(capacity: 3)

    private let capacity: Int
    private let lock = NSLock()
    private var entries: [(key: String, file: StagedFile)] = []

    init(capacity: Int) { self.capacity = capacity }

    /// A path alone can later name a different photo (a rename onto it, a
    /// replaced file), so each key also carries the original's content
    /// identity, and an asset without one is never kept.
    static func key(for asset: AssetRef) -> String? {
      if let catalog = asset.catalog, let stamp = catalog.originalStamp {
        return "cloud|\(catalog.serverID.absoluteString)|\(catalog.absPath)|\(stamp)"
      }
      // An SMB `stableID` is the content-derived Maple id, or the path when
      // none could be derived; only the former identifies the bytes.
      if let smbSourceID = asset.smbSourceID, let smbPath = asset.smbPath,
        let contentID = asset.stableID, contentID != smbPath
      {
        return "smb|\(smbSourceID.uuidString)|\(smbPath)|\(contentID)"
      }
      return nil
    }

    fileprivate func file(for key: String) -> StagedFile? {
      lock.withLock {
        guard let index = entries.firstIndex(where: { $0.key == key }) else { return nil }
        let entry = entries.remove(at: index)
        // The system may clear the temporary directory under a long-running process.
        guard FileManager.default.fileExists(atPath: entry.file.url.path) else { return nil }
        entries.append(entry)
        return entry.file
      }
    }

    fileprivate func remember(_ file: StagedFile, for key: String) {
      // Evicted copies are released after unlocking: the last reference deletes the directory.
      let evicted: [StagedFile] = lock.withLock {
        entries.removeAll { $0.key == key }
        entries.append((key, file))
        let overflow = max(0, entries.count - capacity)
        let dropped = entries.prefix(overflow).map(\.file)
        entries.removeFirst(overflow)
        return dropped
      }
      withExtendedLifetime(evicted) {}
    }
  }

  /// Ownership follows the task result, including a completion after teardown.
  /// Releasing the session releases its staged copy; the original is untouched.
  fileprivate final class StagedFile: @unchecked Sendable {
    let directory: URL
    let url: URL
    private let cleanup = NSLock()
    private var removed = false

    init(extensionHint: String?) throws {
      directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-render-\(UUID().uuidString)", isDirectory: true)
      let suffix = (extensionHint ?? "").filter { $0.isLetter || $0.isNumber }
      url = directory.appendingPathComponent("original").appendingPathExtension(suffix)
      try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    }

    func remove() {
      cleanup.withLock {
        guard !removed else { return }
        removed = true
        try? FileManager.default.removeItem(at: directory)
      }
    }
    deinit { remove() }
  }
}
