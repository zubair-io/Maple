// ThumbnailDiskCache.swift — .maple/ folder thumbnail cache compatible with
// Maple Hosted and Maple Self Hosted (spec § 08 / § 05).
//
// File: .maple/thumbs/<filename.ext>.avif — the asset's own filename,
//   extension included, matching `.maple/previews/<filename.ext>.avif` and
//   every other platform (#4793). Naming by basename (not the full path)
//   lets `.maple/thumbs/` travel with the photos. An unstamped legacy entry
//   cannot prove which original/XMP produced it, so it is regenerated.
// Location: always the asset's OWN folder's `.maple/thumbs/`, never the most
// recently configured folder's — the unified Timeline shows every saved folder
// at once, and a sibling or parent folder's cache must not answer for (or be
// written by) another folder's same-named file (#5033).
// Memory key: `memoryKey(for:)`, a hash of the full path, for the same reason;
// the basename hash (`cacheKey(for:)`) only names the frozen legacy file.
//
// Bounds: 100 image entries + 600 data entries (both least recently used) in
// memory, plus a 2000-entry `NSCache` for the sync peek; disk is not evicted.
// `shared` reads a per-device packed JPEG copy (`HotThumbTier`) before the AVIF.
//
// Migration note: pre-2026-05 builds keyed thumbs by `MD5(url.path)`
// (32 hex chars). Existing entries at the old key are harmless orphans
// that stay, since nothing evicts disk — we deliberately do NOT sweep them,
// since a regex-based cleanup risks deleting unrelated
// files in `.maple/thumbs/`. Same precedent applies to the JPEG→AVIF format
// migration (thumbnail AVIF epic): existing `.jpg` entries are left as
// orphans rather than fallback-read — the cache is treated as cold and
// regenerates under `.avif`.
//
// Sourceless assets (PhotoKit, Self-Hosted browse) are the exception to the
// `.maple/thumbs/` scheme above (#2763): they have no filesystem URL, so no
// folder of their own, and `thumbnailData(forKey:)`/`storeThumbnailData(forKey:)`
// key by the asset's own stable id instead and, having no folder of their
// own, live at a FIXED location under the app's Caches directory
// (`sourcelessCacheDir`). Writing them into whichever local folder was open
// was the #2763 bug: unreadable by a fresh session or another folder.

import CoreImage
import Foundation

// MARK: - ThumbnailDiskCache

/// One URL-keyed thumbnail cache hit. `memoryKey` ties a later
/// `markDecodable` to the exact entry that was read.
public struct CachedThumbnail: Sendable {
  public let data: Data
  public let isKnownDecodable: Bool
  let memoryKey: String
}

public actor ThumbnailDiskCache {
  public static let shared = ThumbnailDiskCache(hotTier: HotThumbTier.shared)

  private let fm = FileManager.default
  private var memCache = RecencyOrderedStore<String, CIImage>(
    capacity: ThumbnailDiskCache.maxMemEntries)
  private var dataMemCache = RecencyOrderedStore<String, Data>(
    capacity: ThumbnailDiskCache.maxDataEntries)
  /// `dataMemCache` keys whose current bytes a caller has seen decode.
  private var decodableDataKeys: Set<String> = []
  /// The source's change token each sourceless entry's bytes were fetched for.
  private var fetchedTokens = RecencyOrderedStore<String, String>(
    capacity: ThumbnailDiskCache.maxFetchedTokens)
  /// Bumped by every sourceless store, so a token read before the store is
  /// never written back over it.
  private var sourcelessStoreGeneration = 0
  /// Per hashed key, how often `removeThumbnail(forKey:)` dropped it: a fetch
  /// that began before a removal must not store its answer after it.
  private var sourcelessRemovals: [String: Int] = [:]
  private static let maxFetchedTokens = 20_000
  /// Packed JPEG copies read before `.maple/thumbs/` (#6464); nil reads the
  /// AVIFs only, as every instance but `shared` does.
  private let hotTier: HotThumbTier?

  init(hotTier: HotThumbTier? = nil) {
    self.hotTier = hotTier
  }

  private static let maxMemEntries = 100
  // Bytes are ~20-60 KB, so 600 is ~12-36 MB: enough for a full screen of a
  // dense 5K grid plus scroll-back, where 100 evicted visible cells (#6017).
  private static let maxDataEntries = 600

  /// On-disk store for SOURCELESS thumbnails (PhotoKit, SMB) — #2763. A
  /// sourceless asset has no local folder, so its thumbnail lives at a fixed
  /// location under the app's own Caches directory rather than in whatever
  /// local folder happens to be open.
  private let sourcelessCacheDir: URL = {
    let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first!
    let dir =
      caches
      .appendingPathComponent("app.justmaple.aperture", isDirectory: true)
      .appendingPathComponent("sourceless-thumbs", isDirectory: true)
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    return dir
  }()

  /// Thumbnail target size per spec § 03 (256 px long edge).
  public static let defaultThumbSize = CGSize(width: 256, height: 256)

  // MARK: - Nonisolated synchronous peek (M1 scale-zoom)
  //
  // NSCache is internally thread-safe, so it can be stored as a `let` on the
  // actor and read from a `nonisolated` context without an actor hop.
  // Every write to `dataMemCache` also writes here; it is capped by its own
  // `countLimit` below (NSCache auto-evicts under memory
  // pressure as well, so the peek may return nil even for a key that was
  // recently stored — the `.task` async path always fills on a miss, which
  // then populates both caches for subsequent sync peeks).
  let syncPeekCache: NSCache<NSString, NSData> = {
    let c = NSCache<NSString, NSData>()
    // Hold enough that already-seen thumbnails aren't evicted while
    // browsing/zooming a large folder — eviction makes the sync peek miss
    // and flashes the placeholder on a repacked/rewindowed cell. AVIF
    // thumbnails are small; NSCache still purges under real memory pressure.
    c.countLimit = 2000
    return c
  }()

  // MARK: - Configure

  /// Prepare the open folder's `.maple/thumbs/`.
  public func configure(folderURL: URL) {
    let thumbDir = folderURL.appendingPathComponent(".maple").appendingPathComponent("thumbs")
    try? fm.createDirectory(at: thumbDir, withIntermediateDirectories: true)
  }

  // MARK: - Read

  /// Return a CIImage thumbnail for the given asset URL, or nil if not cached.
  public func thumbnail(for assetURL: URL) -> CIImage? {
    let key = Self.memoryKey(for: assetURL)
    // 1. Memory
    if let img = memCache.touch(key) { return img }
    // 2. Disk
    let fileURL = thumbFileURL(for: assetURL)
    guard LocalDerivativeSourceStamp.isFresh(fileURL, for: assetURL),
      let data = readThumb(at: fileURL, legacyKey: cacheKey(for: assetURL)),
      let ci = CIImage(data: data)
    else { return nil }
    memCache.set(ci, for: key)
    return ci
  }

  /// Return AVIF bytes for the given asset URL, or nil if not cached.
  /// Preferred entry-point for UI cells that render via `Image(data:)`.
  ///
  /// Does NOT delegate to `thumbnailData(forKey:)` (#2763): that overload
  /// reads from `sourcelessCacheDir`, right for a sourceless stable id and
  /// wrong for a URL-backed local asset, whose thumbnail lives in its own
  /// folder's `.maple/thumbs/`.
  public nonisolated func thumbnailData(for assetURL: URL) async -> Data? {
    await cachedThumbnail(for: assetURL)?.data
  }

  /// `thumbnailData(for:)` plus whether a caller already proved these exact
  /// bytes decode (`markDecodable`), so a warm grid cell is not re-decoded
  /// just to be checked on every load (#6010). The stats and the disk read
  /// run off the actor, so on a NAS one cell's round trips do not hold up
  /// every other cell's memory hit (#6017).
  public nonisolated func cachedThumbnail(
    for assetURL: URL, priority: BoundedAsyncSemaphore.Priority = .standard
  ) async -> CachedThumbnail? {
    guard
      let signature = try? await FileReads.run(
        assetURL, { LocalDerivativeSourceStamp.signature(for: assetURL) })
    else { return nil }
    let key = Self.memoryKey(for: assetURL, sourceSignature: signature)
    if let hit = await rememberedThumbnail(forMemoryKey: key) { return hit }
    guard
      let slot = try? await Self.diskReadSlots.lease(
        priority: priority, limit: Self.diskReadLimit)
    else { return nil }
    let read = try? await FileReads.run(assetURL) { [hotTier] in
      Self.readStored(for: assetURL, signature: signature, hotTier: hotTier)
    }
    await slot.end()
    guard let stored = read else { return nil }
    if let hotKey = stored.copyToHotKey { hotTier?.copyLater(stored.data, forKey: hotKey) }
    return await rememberReadThumbnail(
      stored.data, forMemoryKey: key, isKnownDecodable: stored.isKnownDecodable)
  }

  private typealias StoredThumbnail = (
    data: Data, isKnownDecodable: Bool, copyToHotKey: String?
  )

  /// The packed copy when there is one, else the file in `.maple/thumbs/`.
  private nonisolated static func readStored(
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
  private static let diskReadLimit = Duration.seconds(5)

  /// Disk reads block the thread they run on, and on a network share each one
  /// is a round trip. A large folder scrolled into view would otherwise put
  /// one blocking read on every thread of the shared pool at once (#6284).
  /// The original's stat for the memory key stays outside the slots, so a
  /// memory hit never queues behind other tiles' slow reads (#6017).
  static let diskReadSlots = BoundedAsyncSemaphore(value: 4)

  private nonisolated static func readFreshThumb(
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

  private func rememberedThumbnail(forMemoryKey key: String) -> CachedThumbnail? {
    dataMemCache.touch(key).map {
      CachedThumbnail(data: $0, isKnownDecodable: decodableDataKeys.contains(key), memoryKey: key)
    }
  }

  // A store that landed while the disk read was in flight wins over the read.
  // `isKnownDecodable` is for a file this app wrote itself and that still has
  // the size and modification time recorded then.
  private func rememberReadThumbnail(
    _ data: Data, forMemoryKey key: String, isKnownDecodable: Bool = false
  ) -> CachedThumbnail {
    if let current = rememberedThumbnail(forMemoryKey: key) { return current }
    rememberData(data, forMemoryKey: key)
    if isKnownDecodable { decodableDataKeys.insert(key) }
    return CachedThumbnail(data: data, isKnownDecodable: isKnownDecodable, memoryKey: key)
  }

  /// Record that `hit`'s bytes decoded, unless the entry was replaced since.
  public func markDecodable(_ hit: CachedThumbnail) {
    guard dataMemCache.peek(hit.memoryKey) == hit.data else { return }
    decodableDataKeys.insert(hit.memoryKey)
  }

  /// Evict an unreadable URL-backed thumbnail so `ThumbnailLoader` can
  /// rebuild the disposable derivative from the source image.
  public func removeThumbnail(for assetURL: URL) {
    let key = Self.memoryKey(for: assetURL)
    memCache.remove(key)
    forgetData(forMemoryKey: key)
    syncPeekCache.removeObject(forKey: key as NSString)
    LocalDerivativeSourceStamp.remove(thumbFileURL(for: assetURL))
    MapleSidecarPaths.removeDerivative(
      at: MapleSidecarPaths.thumbURL(for: assetURL),
      legacy: MapleSidecarPaths.legacyThumbURL(for: assetURL), fileManager: fm)
  }

  /// Return AVIF bytes for an opaque stable key (e.g. an SMB content id or a
  /// PHAsset local identifier). Used by sourceless assets (PhotoKit, SMB) with
  /// no local folder of their own.
  /// Note: pre-2026-05 this overload used MD5 of the key; it now uses
  /// `sha256Prefix16`, so any pre-existing entries at the old MD5 path are
  /// orphans.
  public nonisolated func thumbnailData(forKey key: String) async -> Data? {
    let hashed = MapleThumbCacheKey.sha256Prefix16(key)
    if let remembered = await rememberedThumbnail(forMemoryKey: hashed) {
      return remembered.data
    }
    guard let data = Self.readThumb(at: sourcelessFileURL(forHashedKey: hashed), legacyKey: hashed)
    else { return nil }
    return await rememberReadThumbnail(data, forMemoryKey: hashed).data
  }

  /// The cached bytes for `key`, unless they were fetched for a change token
  /// other than `currentToken`: the source has replaced its thumbnail since,
  /// so that is a miss. An entry with no token beside it is taken as current
  /// and given this one, and a nil `currentToken` skips the check. The token
  /// is no part of the key or the file name.
  public nonisolated func thumbnailData(forKey key: String, currentToken: String?) async -> Data? {
    guard let currentToken else { return await thumbnailData(forKey: key) }
    let hashed = MapleThumbCacheKey.sha256Prefix16(key)
    let fileURL = sourcelessFileURL(forHashedKey: hashed)
    let probe = await sourcelessProbe(forHashedKey: hashed)
    let fetchedFor = probe.token ?? Self.readFetchedToken(for: fileURL)
    if let fetchedFor, fetchedFor != currentToken { return nil }
    let stored: Data? =
      if let warm = probe.data { warm } else { await thumbnailData(forKey: key) }
    guard let data = stored else { return nil }
    if probe.token == nil {
      await rememberFetchedToken(
        currentToken, forHashedKey: hashed, unlessStoredSince: probe.generation,
        stamping: fetchedFor == nil ? fileURL : nil)
    }
    return data
  }

  /// One actor call for the warm path: the remembered bytes, the token they
  /// were fetched for, and the store generation both were read at.
  private func sourcelessProbe(forHashedKey hashed: String) -> (
    data: Data?, token: String?, generation: Int
  ) {
    (dataMemCache.touch(hashed), fetchedTokens.peek(hashed), sourcelessStoreGeneration)
  }

  private func rememberFetchedToken(
    _ token: String, forHashedKey hashed: String, unlessStoredSince generation: Int,
    stamping fileURL: URL?
  ) {
    guard generation == sourcelessStoreGeneration else { return }
    fetchedTokens.set(token, for: hashed)
    if let fileURL { Self.writeFetchedToken(token, for: fileURL) }
  }

  /// Gives each cached thumbnail that has no token beside it the one in
  /// `tokens`, keyed like `storeThumbnailData(_:forKey:)`. Entries that are
  /// not cached, or already have a token, are left alone.
  public func adoptChangeTokens(_ tokens: [String: String]) {
    for (key, token) in tokens {
      let fileURL = sourcelessFileURL(forHashedKey: hashKey(key))
      guard fm.fileExists(atPath: fileURL.path),
        !fm.fileExists(atPath: Self.tokenStampURL(for: fileURL).path)
      else { continue }
      Self.writeFetchedToken(token, for: fileURL)
    }
  }

  private nonisolated static func tokenStampURL(for fileURL: URL) -> URL {
    fileURL.appendingPathExtension("token")
  }

  private nonisolated static func readFetchedToken(for fileURL: URL) -> String? {
    try? String(contentsOf: tokenStampURL(for: fileURL), encoding: .utf8)
  }

  private nonisolated static func writeFetchedToken(_ token: String, for fileURL: URL) {
    try? token.write(to: tokenStampURL(for: fileURL), atomically: true, encoding: .utf8)
  }

  /// Whether `key` has a thumbnail on disk, without reading it into memory.
  public nonisolated func hasSourcelessThumbnailFile(forKey key: String) -> Bool {
    let hashed = MapleThumbCacheKey.sha256Prefix16(key)
    return FileManager.default.fileExists(atPath: sourcelessFileURL(forHashedKey: hashed).path)
  }

  private nonisolated func sourcelessFileURL(forHashedKey hashed: String) -> URL {
    sourcelessCacheDir.appendingPathComponent(MapleThumbCacheKey.thumbFilename(forKey: hashed))
  }

  // MARK: - Nonisolated synchronous memory peek

  /// Synchronous, non-awaiting peek into `syncPeekCache`. Returns AVIF bytes
  /// if the thumbnail is already in the NSCache hot store; returns `nil` on
  /// any miss (disk not consulted — no blocking I/O). Safe to call from any
  /// context (nonisolated, main thread, a gesture handler) because NSCache is
  /// internally thread-safe.
  ///
  /// Key derivation mirrors `thumbnailData(forKey:)`: pass the stable ID of a
  /// sourceless asset, the same input you would pass to
  /// `storeThumbnailData(_:forKey:)`. URL-backed assets use `syncPeekData(for:)`.
  public nonisolated func syncPeekData(forKey key: String) -> Data? {
    let hashed = MapleThumbCacheKey.sha256Prefix16(key)
    return syncPeekCache.object(forKey: hashed as NSString) as Data?
  }

  /// `syncPeekData(forKey:)` for a URL-backed asset, keyed the way its
  /// thumbnail was stored (`memoryKey(for:)`).
  public nonisolated func syncPeekData(for assetURL: URL) -> Data? {
    syncPeekCache.object(forKey: Self.memoryKey(for: assetURL) as NSString) as Data?
  }

  // MARK: - Write

  /// Store a CIImage thumbnail as AVIF (`ThumbnailEncoder.quality`).
  public func storeThumbnail(_ image: CIImage, for assetURL: URL) {
    let key = Self.memoryKey(for: assetURL)
    memCache.set(image, for: key)

    let fileURL = thumbFileURL(for: assetURL, creatingDirectory: true)
    let ctx = CIContext()
    guard let data = ThumbnailEncoder.encode(image, ctx: ctx) else { return }
    rememberData(data, forMemoryKey: key)
    if (try? data.write(to: fileURL, options: .atomic)) != nil {
      Self.stampWrite(data, at: fileURL, for: assetURL)
    }
  }

  // A bad encode keeps the plain stamp, so the next read's readability check still removes it.
  private static func stampWrite(_ data: Data, at fileURL: URL, for assetURL: URL) {
    if ThumbnailReadability.isUsable(data) {
      LocalDerivativeSourceStamp.recordOwnWrite(fileURL, for: assetURL)
    } else {
      LocalDerivativeSourceStamp.record(fileURL, for: assetURL)
    }
  }

  private static func stampWrite(_ data: Data, at fileURL: URL, sourceSignature: String) throws {
    if ThumbnailReadability.isUsable(data) {
      try LocalDerivativeSourceStamp.recordOwnWrite(fileURL, sourceSignature: sourceSignature)
    } else {
      try LocalDerivativeSourceStamp.record(fileURL, sourceSignature: sourceSignature)
    }
  }

  /// Store pre-encoded AVIF bytes. Used by `ThumbnailLoader` which encodes
  /// off-actor (avoids blocking the cache actor on the encode round-trip).
  ///
  /// Does NOT delegate to `storeThumbnailData(_:forKey:)` (#2763) — see
  /// `thumbnailData(for:)`'s doc comment: the two write to different
  /// directories.
  public func storeThumbnailData(_ data: Data, for assetURL: URL) {
    let key = Self.memoryKey(for: assetURL)
    rememberData(data, forMemoryKey: key)
    let fileURL = thumbFileURL(for: assetURL, creatingDirectory: true)
    if (try? data.write(to: fileURL, options: .atomic)) != nil {
      Self.stampWrite(data, at: fileURL, for: assetURL)
    }
  }

  /// A sidecar render may outlive an external XMP replacement. Publish only
  /// under the signature captured before its source was read, never under a
  /// newer signature sampled after pixels were produced.
  public func storeThumbnailDataIfCurrent(
    _ data: Data, for assetURL: URL, sourceSignature: String
  ) -> Bool {
    guard LocalDerivativeSourceStamp.matches(sourceSignature, for: assetURL) else { return false }
    let key = Self.memoryKey(for: assetURL, sourceSignature: sourceSignature)
    let fileURL = thumbFileURL(for: assetURL, creatingDirectory: true)
    LocalDerivativeSourceStamp.remove(fileURL)
    let persisted =
      (try? data.write(to: fileURL, options: .atomic)) != nil
      && LocalDerivativeSourceStamp.matches(sourceSignature, for: assetURL)
      && (try? Self.stampWrite(data, at: fileURL, sourceSignature: sourceSignature)) != nil
    if !persisted {
      LocalDerivativeSourceStamp.remove(fileURL)
      try? fm.removeItem(at: fileURL)
    }
    // Cache persistence is optional; a current render is still usable now.
    guard LocalDerivativeSourceStamp.matches(sourceSignature, for: assetURL) else { return false }
    rememberData(data, forMemoryKey: key)
    return true
  }

  /// Store pre-encoded AVIF bytes under an opaque stable key. Sibling of the
  /// URL-keyed overload — used for sourceless assets keyed by `AssetRef.id`.
  ///
  /// `token` is the source's change token the bytes were fetched for. It is
  /// kept in memory for the warm read and in a stamp beside the file, so it
  /// survives a relaunch; a store without one clears any earlier token.
  /// `unlessRemovedSince` is a `sourcelessRemovalCount(forKey:)` read when
  /// the fetch began; the bytes are dropped if the key was removed since.
  public func storeThumbnailData(
    _ data: Data, forKey key: String, token: String? = nil, unlessRemovedSince removals: Int? = nil
  ) {
    let hashed = hashKey(key)
    if let removals, sourcelessRemovals[hashed, default: 0] != removals { return }
    rememberData(data, forMemoryKey: hashed)
    sourcelessStoreGeneration += 1
    if let token { fetchedTokens.set(token, for: hashed) } else { fetchedTokens.remove(hashed) }
    let fileURL = sourcelessFileURL(forHashedKey: hashed)
    try? fm.removeItem(at: Self.tokenStampURL(for: fileURL))
    guard (try? data.write(to: fileURL, options: .atomic)) != nil, let token else { return }
    Self.writeFetchedToken(token, for: fileURL)
  }

  /// How often the sourceless thumbnail for `key` has been removed.
  public func sourcelessRemovalCount(forKey key: String) -> Int {
    sourcelessRemovals[hashKey(key), default: 0]
  }

  /// Drops a sourceless thumbnail its source reports as replaced (#6259).
  public func removeThumbnail(forKey key: String) {
    let hashed = hashKey(key)
    sourcelessRemovals[hashed, default: 0] += 1
    forgetData(forMemoryKey: hashed)
    syncPeekCache.removeObject(forKey: hashed as NSString)
    sourcelessStoreGeneration += 1
    fetchedTokens.remove(hashed)
    let fileURL = sourcelessFileURL(forHashedKey: hashed)
    try? fm.removeItem(at: fileURL)
    try? fm.removeItem(at: Self.tokenStampURL(for: fileURL))
  }

  /// `<asset folder>/.maple/thumbs/<filename.ext>.avif`, the shared unhashed
  /// thumb name (#4793) in the asset's own folder (#5033).
  private func thumbFileURL(for assetURL: URL, creatingDirectory: Bool = false) -> URL {
    let fileURL = MapleSidecarPaths.thumbURL(for: assetURL)
    if creatingDirectory {
      try? fm.createDirectory(
        at: fileURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    }
    return fileURL
  }

  /// One read on a hit. A source-stamped canonical hit is eligible for reuse;
  /// an unstamped legacy sibling cannot pass the freshness gate above.
  private func readThumb(at fileURL: URL, legacyKey: String) -> Data? {
    Self.readThumb(at: fileURL, legacyKey: legacyKey)
  }

  private nonisolated static func readThumb(at fileURL: URL, legacyKey: String) -> Data? {
    MapleSidecarPaths.readDerivative(
      at: fileURL,
      legacy: fileURL.deletingLastPathComponent()
        .appendingPathComponent(MapleThumbCacheKey.legacyThumbFilename(forKey: legacyKey)),
      fileManager: .default)
  }

  // MARK: - Cache key

  /// Basename hash: names the frozen legacy thumb (`<key>.v25.avif`).
  public static func cacheKey(for url: URL) -> String {
    return MapleThumbCacheKey.sha256Prefix16(url.lastPathComponent)
  }

  nonisolated func cacheKey(for url: URL) -> String {
    return Self.cacheKey(for: url)
  }

  /// In-memory, sync-peek and coalescing key for a URL-backed asset: a
  /// full-path hash, so same-named files from two folders never share an entry
  /// and a file keeps one key whichever folder is open (#5033).
  public static func memoryKey(for url: URL) -> String {
    memoryKey(for: url, sourceSignature: LocalDerivativeSourceStamp.signature(for: url))
  }

  private static func memoryKey(for url: URL, sourceSignature: String) -> String {
    MapleThumbCacheKey.sha256Prefix16(
      "path:" + url.standardizedFileURL.path + "|" + sourceSignature)
  }

  /// File stem and memory key for a sourceless asset's opaque stable id.
  private func hashKey(_ string: String) -> String {
    return MapleThumbCacheKey.sha256Prefix16(string)
  }

  /// Write the hot tier's index, so the next launch opens it without a scan.
  /// Call when the app goes to the background.
  public nonisolated func saveHotTierIndex() {
    hotTier?.saveIndex()
  }

  // MARK: - Memory pressure

  /// Drop all but `percent`% of in-memory entries. Called from
  /// `ThumbnailLoader.handleMemoryPressure()` in response to system-level
  /// memory warnings.
  public func shrinkMemCache(to percent: Int) {
    fetchedTokens = RecencyOrderedStore(capacity: Self.maxFetchedTokens)
    let keep = max(1, (Self.maxMemEntries * max(0, min(100, percent))) / 100)
    while memCache.count > keep, memCache.removeOldest() != nil {}
    let keepData = max(1, (Self.maxDataEntries * max(0, min(100, percent))) / 100)
    while dataMemCache.count > keepData, let key = dataMemCache.removeOldest() {
      decodableDataKeys.remove(key)
    }
  }

  /// Every write replaces the bytes, so any earlier decode proof is void.
  private func rememberData(_ data: Data, forMemoryKey key: String) {
    if let evicted = dataMemCache.set(data, for: key) { decodableDataKeys.remove(evicted) }
    decodableDataKeys.remove(key)
    syncPeekCache.setObject(data as NSData, forKey: key as NSString)
  }

  private func forgetData(forMemoryKey key: String) {
    dataMemCache.remove(key)
    decodableDataKeys.remove(key)
  }
}
