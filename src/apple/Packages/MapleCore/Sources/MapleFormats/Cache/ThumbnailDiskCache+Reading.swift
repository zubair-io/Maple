import Foundation

// Reading one stored thumbnail, off the actor.
extension ThumbnailDiskCache {
  typealias StoredThumbnail = (
    data: Data, isKnownDecodable: Bool, copyToHotKey: String?
  )

  /// The packed copy when there is one, else the file in `.maple/thumbs/`.
  nonisolated static func readStored(
    for assetURL: URL, signature: String, hotTier: HotThumbTier?
  ) -> StoredThumbnail? {
    let hotKey = hotTier.flatMap { _ in
      HotThumbTier.key(
        sourceSignature: signature, thumbURL: MapleSidecarPaths.thumbURL(for: assetURL),
        assetURL: assetURL)
    }
    if let hotKey, let jpeg = hotTier?.jpeg(forKey: hotKey) { return (jpeg, true, nil) }
    return readFreshThumb(for: assetURL, signature: signature).map {
      ($0.data, $0.isUnchangedOwnWrite, hotKey)
    }
  }

  /// A read out for longer gives its slot to the next tile.
  static let diskReadLimit = Duration.seconds(5)

  /// Disk reads block the thread they run on, and on a network share each one
  /// is a round trip. A large folder scrolled into view would otherwise put
  /// one blocking read on every thread of the shared pool at once (#6284).
  /// The original's stat for the memory key stays outside the slots, so a
  /// memory hit never queues behind other tiles' slow reads (#6017).
  static let diskReadSlots = BoundedAsyncSemaphore(value: 4)

  nonisolated static func readFreshThumb(
    for assetURL: URL, signature: String
  ) -> (data: Data, isUnchangedOwnWrite: Bool)? {
    let fileURL = MapleSidecarPaths.thumbURL(for: assetURL)
    // One a cloud provider still has is a miss here; the producer fetches it.
    guard cloudFiles(of: assetURL).allSatisfy(FileArrival.isOnDevice) else { return nil }
    let reading = LocalDerivativeSourceStamp.read(fileURL, signature: signature)
    guard reading.isFresh,
      let data = readThumb(at: fileURL, legacyKey: cacheKey(for: assetURL))
    else { return nil }
    let isUnchangedOwnWrite =
      reading.ownWrite.map { LocalDerivativeSourceStamp.fileMatches($0, at: fileURL) } ?? false
    return (data, isUnchangedOwnWrite)
  }

  /// The stored thumbnail and its stamp, which a cloud provider may hold back.
  package nonisolated static func cloudFiles(of assetURL: URL) -> [URL] {
    let thumbnail = MapleSidecarPaths.thumbURL(for: assetURL)
    return [thumbnail, LocalDerivativeSourceStamp.stampURL(for: thumbnail)]
  }
}
