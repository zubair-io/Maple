import Foundation

/// Three writers share each preview file, so the source check, write and stamp
/// run under one lock per path: an older develop can neither land under a newer
/// stamp nor delete a newer file (#5346). Never held across an await.
final class DisplayPreviewStore: @unchecked Sendable {
  static let shared = DisplayPreviewStore()

  var afterSourceCheck: (@Sendable () -> Void)?

  /// Returns true when the preview on disk is now current for `sourceSignature`.
  /// With `keepFresh`, an already-fresh file is left untouched.
  func store(
    _ data: Data, assetURL: URL, sourceSignature: String, keepFresh: Bool
  ) -> Bool {
    let previewURL = MapleSidecarPaths.previewURL(for: assetURL)
    return Self.withLock(for: previewURL) {
      if keepFresh,
        ThumbnailLoader.freshDisplayPreviewData(previewURL: previewURL, assetURL: assetURL) != nil
      {
        return true
      }
      guard LocalDerivativeSourceStamp.matches(sourceSignature, for: assetURL) else {
        return false
      }
      afterSourceCheck?()
      return commit(
        data, previewURL: previewURL, assetURL: assetURL, sourceSignature: sourceSignature)
    }
  }

  /// The editor's bytes are current as of this write: the stamp is sampled under
  /// the lock, so a producer commit cannot interleave between the two.
  func storeEditorPreview(_ data: Data, previewURL: URL, assetURL: URL?) {
    Self.withLock(for: previewURL) {
      _ = commit(
        data, previewURL: previewURL, assetURL: assetURL,
        sourceSignature: assetURL.map(LocalDerivativeSourceStamp.signature(for:)))
    }
  }

  private func commit(
    _ data: Data, previewURL: URL, assetURL: URL?, sourceSignature: String?
  ) -> Bool {
    try? FileManager.default.createDirectory(
      at: previewURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    LocalDerivativeSourceStamp.remove(previewURL)
    let wrote = (try? data.write(to: previewURL, options: .atomic)) != nil
    guard let assetURL, let sourceSignature else { return wrote }
    let persisted =
      wrote && LocalDerivativeSourceStamp.matches(sourceSignature, for: assetURL)
      && (try? LocalDerivativeSourceStamp.record(
        previewURL, sourceSignature: sourceSignature)) != nil
    if !persisted {
      LocalDerivativeSourceStamp.remove(previewURL)
      try? FileManager.default.removeItem(at: previewURL)
    }
    return persisted
  }

  // `locks` and `holders` are only touched under `table`.
  private static let table = NSLock()
  nonisolated(unsafe) private static var locks: [String: NSLock] = [:]
  nonisolated(unsafe) private static var holders: [String: Int] = [:]

  private static func withLock<T>(for previewURL: URL, _ body: () -> T) -> T {
    let path = previewURL.standardizedFileURL.path
    let lock: NSLock = table.withLock {
      holders[path, default: 0] += 1
      return locks[path]
        ?? {
          let created = NSLock()
          locks[path] = created
          return created
        }()
    }
    defer {
      table.withLock {
        holders[path, default: 1] -= 1
        if holders[path] == 0 {
          holders[path] = nil
          locks[path] = nil
        }
      }
    }
    return lock.withLock(body)
  }
}
