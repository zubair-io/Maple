// ThumbnailDiskCache+Writing.swift — changes to a photo's stored thumbnail.
// A disk or share that has stopped answering holds a Dispatch thread, never
// the cache actor, which every tile's memory hit goes through (#6860).

import Foundation

extension ThumbnailDiskCache {
  /// Prepare the open folder's `.maple/thumbs/`.
  public nonisolated func configure(folderURL: URL) async {
    let thumbs = folderURL.appendingPathComponent(".maple").appendingPathComponent("thumbs")
    _ = try? await FileReads.run(thumbs) {
      try FileManager.default.createDirectory(at: thumbs, withIntermediateDirectories: true)
    }
  }

  /// Store pre-encoded AVIF bytes.
  ///
  /// Does NOT delegate to `storeThumbnailData(_:forKey:)` (#2763) — see
  /// `thumbnailData(for:)`'s doc comment: the two write to different
  /// directories.
  public func storeThumbnailData(_ data: Data, for assetURL: URL) async {
    await inTurn(for: assetURL) { [self] in
      guard let key = try? await FileReads.run(assetURL, { Self.memoryKey(for: assetURL) })
      else { return }
      await remember(data, forMemoryKey: key)
      let isKnownDecodable = try? await FileReads.run(assetURL) { () -> Bool in
        let fileURL = Self.thumbFileURL(for: assetURL, creatingDirectory: true)
        try data.write(to: fileURL, options: .atomic)
        return Self.stampWrite(data, at: fileURL, for: assetURL)
      }
      if isKnownDecodable == true {
        await markDecodable(
          CachedThumbnail(data: data, isKnownDecodable: true, memoryKey: key))
      }
    }
  }

  /// A sidecar render may outlive an external XMP replacement. Publish only
  /// under the signature captured before its source was read, never under a
  /// newer signature sampled after pixels were produced.
  public func storeThumbnailDataIfCurrent(
    _ data: Data, for assetURL: URL, sourceSignature: String
  ) async -> Bool {
    await inTurn(for: assetURL) { [self] in
      let written = try? await FileReads.run(assetURL) {
        Self.write(data, for: assetURL, sourceSignature: sourceSignature)
      }
      guard let written, written.isCurrent else { return false }
      await remember(
        data, forMemoryKey: Self.memoryKey(for: assetURL, sourceSignature: sourceSignature),
        isKnownDecodable: written.isKnownDecodable)
      return true
    }
  }

  /// Whether `data` still shows the photo as it is. Cache persistence is
  /// optional; a current render is still usable now.
  private nonisolated static func write(
    _ data: Data, for assetURL: URL, sourceSignature: String
  ) -> (isCurrent: Bool, isKnownDecodable: Bool) {
    guard LocalDerivativeSourceStamp.matches(sourceSignature, for: assetURL) else {
      return (false, false)
    }
    let fileURL = thumbFileURL(for: assetURL, creatingDirectory: true)
    LocalDerivativeSourceStamp.remove(fileURL)
    var isKnownDecodable: Bool?
    if (try? data.write(to: fileURL, options: .atomic)) != nil,
      LocalDerivativeSourceStamp.matches(sourceSignature, for: assetURL)
    {
      isKnownDecodable = try? stampWrite(data, at: fileURL, sourceSignature: sourceSignature)
    }
    if isKnownDecodable == nil {
      LocalDerivativeSourceStamp.remove(fileURL)
      try? FileManager.default.removeItem(at: fileURL)
    }
    return (
      LocalDerivativeSourceStamp.matches(sourceSignature, for: assetURL), isKnownDecodable ?? false
    )
  }

  /// Evict an unreadable URL-backed thumbnail so `ThumbnailLoader` can
  /// rebuild the disposable derivative from the source image.
  public func removeThumbnail(for assetURL: URL) async {
    await inTurn(for: assetURL) { [self] in
      guard let key = try? await FileReads.run(assetURL, { Self.memoryKey(for: assetURL) })
      else { return }
      await forget(memoryKey: key)
      _ = try? await FileReads.run(assetURL) {
        LocalDerivativeSourceStamp.remove(Self.thumbFileURL(for: assetURL))
        MapleSidecarPaths.removeDerivative(
          at: MapleSidecarPaths.thumbURL(for: assetURL),
          legacy: MapleSidecarPaths.legacyThumbURL(for: assetURL), fileManager: .default)
      }
    }
  }

  /// Runs `change` once every earlier change to the same photo's thumbnail is
  /// done, and to its end even when the caller is cancelled meanwhile.
  func inTurn<T: Sendable>(
    for assetURL: URL, _ change: @escaping @Sendable () async -> T
  ) async -> T {
    let path = assetURL.path
    let earlier = lastWrites[path]
    let task = Task.detached(priority: Task.currentPriority) {
      await earlier?.value
      return await change()
    }
    let turn = Task { _ = await task.value }
    lastWrites[path] = turn
    let result = await task.value
    if lastWrites[path] == turn { lastWrites[path] = nil }
    return result
  }
}
