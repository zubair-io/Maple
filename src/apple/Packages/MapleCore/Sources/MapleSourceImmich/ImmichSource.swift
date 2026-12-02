import Foundation
import os

/// An Immich server's timeline or one of its albums, as an `ImageSource` (#6259).
/// Thumbnails and previews are Immich's own; the original is downloaded once
/// into `ImmichOriginalCache` for the editor.
public actor ImmichSource: ImageSource {
  public enum Scope: Hashable, Sendable, Codable {
    case timeline
    case album(id: String)

    public var albumID: String? {
      guard case .album(let id) = self else { return nil }
      return id
    }
  }

  public nonisolated let server: URL
  public let scope: Scope
  private let client: ImmichClient
  private let originals: ImmichOriginalCache
  private let recordedThumbhashes: ImmichRecordedThumbhashes
  /// The thumbhash of each photo in the latest listing, read without an actor hop.
  private nonisolated let listedThumbhashes = OSAllocatedUnfairLock<[String: String]>(
    initialState: [:])
  private var listed: [String: ImmichAsset] = [:]

  public init(
    server: URL, scope: Scope, client: ImmichClient,
    originals: ImmichOriginalCache = .shared,
    thumbhashRoot: URL? = nil
  ) {
    recordedThumbhashes = ImmichRecordedThumbhashes(
      root: thumbhashRoot ?? ImmichRecordedThumbhashes.defaultRoot, server: server)
    self.server = server
    self.scope = scope
    self.client = client
    self.originals = originals
  }

  public nonisolated var listedProvenance: AssetRef.ThumbnailProvenance? {
    ImmichAssetReference(server: server).provenance
  }

  public nonisolated func hostReference(for ref: ImageRef) -> (any Hashable & Sendable)? {
    ImmichAssetReference(server: server)
  }

  /// Immich changes a photo's thumbhash when it renders the thumbnail again,
  /// for example after an edit there (#6259).
  public nonisolated func thumbnailChangeToken(for ref: ImageRef) -> String? {
    listedThumbhashes.withLock { $0[ref.id] }
  }

  public func images() async throws -> [ImageRef] {
    let assets = try await allPhotos(page: 1, collected: [])
    listed = Dictionary(assets.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
    let thumbhashes = Dictionary(
      assets.compactMap { asset in asset.thumbhash.map { (asset.id, $0) } },
      uniquingKeysWith: { first, _ in first })
    if let recorded = recordedThumbhashes.recorded {
      await ThumbnailDiskCache.shared.adoptChangeTokens(recorded)
      recordedThumbhashes.retire()
    }
    listedThumbhashes.withLock { $0 = thumbhashes }
    return assets.map(Self.imageRef)
  }

  private func allPhotos(page: Int, collected: [ImmichAsset]) async throws -> [ImmichAsset] {
    let result = try await client.photos(albumID: scope.albumID, page: page)
    let photos = collected + result.items.filter { $0.type == .image && !$0.isTrashed }
    guard result.nextPage != nil, !result.items.isEmpty else { return photos }
    return try await allPhotos(page: page + 1, collected: photos)
  }

  static func imageRef(_ asset: ImmichAsset) -> ImageRef {
    ImageRef(id: asset.id, displayName: asset.originalFileName, captureDate: asset.captureDate)
  }

  public func thumb(for ref: ImageRef) async throws -> Data? {
    try await client.thumbnail(id: ref.id, size: .thumbnail)
  }

  public func preview(for ref: ImageRef) async throws -> Data? {
    try await client.thumbnail(id: ref.id, size: .preview)
  }

  public func rawBytes(for ref: ImageRef) async throws -> Data {
    try Data(contentsOf: try await originalFile(for: ref), options: .alwaysMapped)
  }

  /// Streams the original into `destination` for drag-out, reusing the cached download.
  public func writeOriginal(
    for ref: ImageRef, to destination: URL,
    onProgress: @escaping @Sendable (Int64, Int64?) -> Void
  ) async throws {
    let cached = try await originalFile(for: ref, progress: onProgress)
    let manager = FileManager.default
    if manager.fileExists(atPath: destination.path) { try manager.removeItem(at: destination) }
    try manager.copyItem(at: cached, to: destination)
  }

  public func originalFile(
    for ref: ImageRef, progress: @escaping @Sendable (Int64, Int64?) -> Void = { _, _ in }
  ) async throws -> URL {
    let asset = try await asset(for: ref.id)
    return try await originals.original(server: server, asset: asset, client: client, progress: progress)
  }

  public func asset(for id: String) async throws -> ImmichAsset {
    if let known = listed[id] { return known }
    let fetched = try await client.asset(id: id)
    listed[id] = fetched
    return fetched
  }

  /// The rating this listing showed, so a store for a never-edited photo needn't fetch it again.
  public func listedRating(for assetID: String) -> Int?? {
    listed[assetID].map { $0.exifInfo?.rating }
  }

  public func sidecarStore(for assetID: String) throws -> ImmichSidecarStore {
    try ImmichSidecarStore(
      server: server, assetID: assetID, client: client, listedRating: listedRating(for: assetID))
  }

  public func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {
    let store = try sidecarStore(for: ref.id)
    _ = try await store.loadIfPresent()
    try await store.writeConfirmed(model: sidecar.model, culling: sidecar.culling)
  }
}
