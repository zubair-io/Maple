import Foundation
import Observation

/// Reload retained Browse, filmstrip and Preview images after an editor save
/// completes (#3957). Asset IDs stay stable across edits; decoded pixels don't.
@MainActor
@Observable
public final class DevelopedImageRevision {
  public static let shared = DevelopedImageRevision()
  public static let didChange = Notification.Name("MapleDevelopedImageDidChange")

  private var revisions = RecentImageRevisions<URL>()
  /// Photos listed without a file URL, by the source that listed them and
  /// their id: two sources may list the same id for different photos.
  private var sourcelessRevisions = RecentImageRevisions<SourcelessRevisionKey>()

  public init() {}

  /// Zero until the photo is edited, then a number that rises with each
  /// edit. Compare it for change; it is not a count of the photo's edits.
  public func revision(for url: URL?) -> UInt64 {
    guard let url else { return 0 }
    return revisions[url]
  }

  public func decodedKey(for id: String, url: URL?) -> String {
    guard let url else { return id }
    let revisionKey = revisions.decodedKey(for: id, at: url)
    guard url.isFileURL, FileManager.default.fileExists(atPath: url.path) else {
      return revisionKey
    }
    // A synced, replaced, or removed XMP can change pixels without going
    // through `didPersist`. A fresh UI cell must not reuse the old bitmap.
    let sourceStamp = LocalDerivativeSourceStamp.signature(for: url)
    return "\(revisionKey):source:\(MapleThumbCacheKey.sha256Prefix16(sourceStamp))"
  }

  /// The revision a view of `source` loads at: the file's for a local
  /// photo, the photo's own for one its source lists without a file URL.
  public func revision(for source: ThumbnailSource) -> UInt64 {
    guard case .thumbnailLoader(let asset, _) = source.resolvedBackend() else { return 0 }
    if let url = asset.primaryURL { return revision(for: url) }
    return sourcelessRevisions[SourcelessRevisionKey(asset)]
  }

  /// Cells, warmers and retained preview seeds must share this same namespace.
  public func decodedKey(for id: String, source: ThumbnailSource) -> String {
    guard let url = source.localAssetURL else { return decodedBaseKey(for: id, source: source) }
    return decodedKey(for: id, url: url)
  }

  /// Stable task identity for a view load. Source stamps are deliberately
  /// excluded: reading them while SwiftUI evaluates a grid cell can block the
  /// main thread on a network-backed folder.
  public func reloadKey(for id: String, source: ThumbnailSource) -> String {
    let revision = revision(for: source)
    return revision == 0 ? id : "\(id):developed:\(revision)"
  }

  private func decodedBaseKey(for id: String, source: ThumbnailSource) -> String {
    guard case .thumbnailLoader(let asset, _) = source.resolvedBackend() else { return id }
    if let url = asset.primaryURL { return revisions.decodedKey(for: id, at: url) }
    return sourcelessRevisions.decodedKey(for: id, at: SourcelessRevisionKey(asset))
  }

  static let sourceStampLookupWidth = 16
  static let sourceStampSlots = BoundedAsyncSemaphore(value: sourceStampLookupWidth)
  /// A lookup out for longer gives its slot to the next tile (#6860).
  private static let sourceStampLimit = Duration.seconds(5)

  /// Resolve the same decoded key as `decodedKey(for:source:)` after the view
  /// starts its load, with filesystem metadata work off the main actor. A
  /// visible cell waits on it, so it runs at user-initiated QoS (#6010).
  /// A caller cancelled before its lookup starts gets the stamp-less key.
  /// Preview pages, the phone hero seed and the editor seed pass
  /// `.interactive`, so their lookup is not queued behind a screenful of
  /// grid cells.
  public func decodedKeyAsync(
    for id: String, source: ThumbnailSource,
    priority: BoundedAsyncSemaphore.Priority = .standard
  ) async -> String {
    await decodedKeyAsync(
      for: id, source: source, priority: priority, sourceStamp: Self.localSourceStamp)
  }

  func decodedKeyAsync(
    for id: String, source: ThumbnailSource,
    priority: BoundedAsyncSemaphore.Priority = .standard,
    sourceStamp: @escaping @Sendable (URL) async -> String?
  ) async -> String {
    let base = decodedBaseKey(for: id, source: source)
    guard let url = source.localAssetURL, url.isFileURL else { return base }
    guard
      let slot = try? await Self.sourceStampSlots.lease(
        priority: priority, limit: Self.sourceStampLimit)
    else { return base }
    guard !Task.isCancelled else {
      await slot.end()
      return base
    }
    // Detached so the file-system lookup can never inherit the main actor.
    let stamp = await Task.detached(priority: .userInitiated) { await sourceStamp(url) }.value
    await slot.end()
    guard let stamp else { return base }
    return "\(base):source:\(MapleThumbCacheKey.sha256Prefix16(stamp))"
  }

  nonisolated static func localSourceStamp(_ url: URL) async -> String? {
    try? await FileReads.run(url) { () -> String? in
      guard FileManager.default.fileExists(atPath: url.path) else { return nil }
      return LocalDerivativeSourceStamp.signature(for: url)
    }
  }

  /// Publish only after both derived-image writes have completed, so a reload
  /// cannot fetch the old display preview over a freshly edited thumbnail.
  public func didPersist(for url: URL) {
    revisions.record(url)
    NotificationCenter.default.post(name: Self.didChange, object: url)
  }

  /// A photo listed without a file URL got a new developed image: the grid
  /// tile and the Preview page load it from the source again. The caller
  /// drops the cached thumbnail first. Only that source's tiles reload: a
  /// photo another source lists under the same id keeps its thumbnail.
  public func didReplaceThumbnail(of asset: AssetRef) {
    guard asset.primaryURL == nil else { return }
    sourcelessRevisions.record(SourcelessRevisionKey(asset))
    NotificationCenter.default.post(name: Self.didChange, object: asset.sourcelessThumbnailKey)
  }
}

/// Keep the most recently edited photos in each namespace. A retained tile
/// can reload on eviction, while an untouched tile keeps its task identity.
private struct RecentImageRevisions<Key: Hashable> {
  private var entries: [Key: UInt64] = [:]
  private var latest: UInt64 = 0
  private var evictedThrough: UInt64 = 0

  subscript(key: Key) -> UInt64 { entries[key, default: 0] }

  mutating func record(_ key: Key) {
    if entries[key] == nil, entries.count == 1_024,
      let oldest = entries.min(by: { $0.value < $1.value })
    {
      entries.removeValue(forKey: oldest.key)
      evictedThrough = oldest.value
    }
    latest &+= 1
    entries[key] = latest
  }

  func decodedKey(for id: String, at key: Key) -> String {
    if let revision = entries[key] { return "\(id):developed:\(revision)" }
    // Don't let an evicted photo reuse a cached bitmap (or an in-flight
    // decode) from before its edit. Only the decoder sees this fallback.
    return evictedThrough == 0 ? id : "\(id):revision-floor:\(evictedThrough)"
  }
}

/// A photo without a file URL, told apart from one another source lists
/// under the same id: by the source's kind and server or account, and for a
/// share by the connection that listed it.
private struct SourcelessRevisionKey: Hashable {
  let provenance: AssetRef.ThumbnailProvenance?
  let smbSourceID: UUID?
  let id: String

  init(_ asset: AssetRef) {
    provenance = asset.thumbnailProvenance
    smbSourceID = asset.smbSourceID
    id = asset.sourcelessThumbnailKey
  }
}

extension ThumbnailSource {
  public var localAssetURL: URL? {
    guard case .thumbnailLoader(let asset, _) = resolvedBackend() else { return nil }
    return asset.primaryURL
  }
}
