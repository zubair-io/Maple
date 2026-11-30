// ImageSource.swift — unified source protocol per spec § 09.
//
// Four concrete implementations (FilesystemSource, SMBSource, PhotoKitSource,
// CloudSource) share this surface so the Browse and EditSession layers
// can treat any photo origin uniformly. A fifth type, ComposedSource, pairs a
// metadata source (typically CloudSource) with a bytes source (SMB on the
// LAN) — see ComposedSource.swift.
//
// Notes:
//   - Every concrete source is an `actor` so the protocol inherits `Actor`.
//     Method calls are implicitly `async` from the outside.
//   - `search(_:)` returns `nil` for sources that can't search (filesystem-
//     level ones). Server-backed sources may return `.some`.
//   - `Sidecar` is a thin bundling of `(AdjustmentModel, CullingState)` — the
//     same pair XMPSidecarStore already reads and writes — so we don't
//     introduce a parallel schema.

import Foundation

// MARK: - ImageRef

/// Stable reference to an asset across sources.
///
/// `id` is the BLAKE3 `maple:id` hex string when known (Bun API, Indexer-
/// populated `.maple/` cache). For raw-only filesystem/SMB/PhotoKit sources
/// that haven't been hashed yet, an opaque source-scoped string is used until
/// the id is computed; consumers should treat it as an opaque primary key.
public struct ImageRef: Sendable, Hashable, Identifiable, Codable {
  /// Stable identifier. Prefer the BLAKE3 `maple:id` hex when available.
  public let id: String

  /// Display name (file basename, PHAsset localIdentifier, etc).
  public let displayName: String

  /// Filesystem or SMB URL, when the source is file-shaped. `nil` for
  /// PhotoKit- and API-backed sources where the notion of a URL is
  /// synthetic.
  public let url: URL?

  /// Share-relative SMB location. Content IDs can identify several copies;
  /// remote I/O must address the specific listed file without a synthetic URL.
  public let smbPath: String?

  /// The SMB connection that listed `smbPath`. A path names a file only on its own share.
  public let smbSourceID: UUID?

  /// Bookmark-resolved ancestor URL that grants security-scoped access to
  /// `url`. Populated by filesystem-shaped sources (FilesystemSource) so
  /// downstream consumers (ImageEditPipeline, ThumbnailLoader) can wrap
  /// their Rust FFI calls in a scope-claim bracket that actually succeeds.
  /// `nil` for sourceless adapters (PhotoKit, SelfHosted).
  public let scopeParentURL: URL?

  /// Capture date when known by the source. PhotoKit and CloudSource (via
  /// AssetDoc.exif.captured_at) provide this; `FilesystemSource` provides
  /// it too (#2274) from the EXIF `DateTimeOriginal` string
  /// `LibraryIndex.LibraryEntry.dateTimeOriginal` already caches for
  /// external-rename detection (#2656) — `nil` only until that cache
  /// warms for a given file (see `ExternalRenameReconciler
  /// .syncFingerprintCache`'s per-scan warm-up cap). SMB does not provide
  /// it yet. Used by the merged timeline (Phase 3 Task 3.6) to sort cells
  /// chronologically across sources.
  public let captureDate: Date?

  /// Server-side `phasset_links[0].phasset_local_id` when this ImageRef is
  /// a cloud-side row that was backed up from PhotoKit. `nil` for non-cloud
  /// rows and for cloud rows that aren't PhotoKit-backed.
  ///
  /// Per-device — different on every device for the same iCloud photo. Kept
  /// as a fallback join key in `MergedTimelineSource.merge`; the preferred
  /// key is `cloudIdentifier` (cross-device stable). When both sides have
  /// a cloudIdentifier the merge uses it; phid is only consulted when the
  /// cloud id is missing (e.g. local-only PhotoKit library).
  public let phassetLink: String?

  /// `PHCloudIdentifier.stringValue` for this asset — stable across every
  /// device on the same iCloud Photos account.
  ///
  /// On a local PhotoKit-backed ImageRef this is resolved via
  /// `PHPhotoLibrary.shared().cloudIdentifierMappings(forLocalIdentifiers:)`
  /// when the adapter enumerates the library. On a cloud-side ImageRef
  /// this is populated from `SearchAssetPHLink.phasset_cloud_id` when any
  /// of the asset's `phasset_links` entries had one at upload time.
  ///
  /// `nil` when iCloud Photos was off on every device that contributed
  /// to this asset, or for rows that pre-date the cloud-id work.
  public let cloudIdentifier: String?

  /// Every `phasset_local_id` recorded on a cloud row — populated from
  /// `phasset_links[*].phasset_local_id`. Used by `MergedTimelineSource`
  /// to walk all entries instead of dropping every link past `[0]`.
  /// `nil` for non-cloud rows.
  public let allPhassetLinks: [String]?

  /// Flattened list of non-nil `phasset_cloud_id` values from this cloud
  /// row's `phasset_links`. Order preserves the underlying `phasset_links`
  /// ordering but `phasset_links` entries without a cloud id are skipped,
  /// so this array is NOT index-aligned with `allPhassetLinks`.
  /// `MergedTimelineSource` only iterates to find a match, so the
  /// alignment isn't needed; if a future caller needs index alignment
  /// it should switch to `[String?]` instead. `nil` for non-cloud rows
  /// and for rows whose links all lack a cloud id.
  public let allCloudIdentifiers: [String]?

  /// The server's `thumb_version` for a cloud row, sent as `?v=` so a cached
  /// thumb is reused until the server re-renders it (#6017). `nil` elsewhere.
  public let thumbVersion: String?

  public init(
    id: String,
    displayName: String,
    url: URL? = nil,
    smbPath: String? = nil,
    smbSourceID: UUID? = nil,
    scopeParentURL: URL? = nil,
    captureDate: Date? = nil,
    phassetLink: String? = nil,
    cloudIdentifier: String? = nil,
    allPhassetLinks: [String]? = nil,
    allCloudIdentifiers: [String]? = nil,
    thumbVersion: String? = nil
  ) {
    self.id = id
    self.displayName = displayName
    self.url = url
    self.smbPath = smbPath
    self.smbSourceID = smbSourceID
    self.scopeParentURL = scopeParentURL
    self.captureDate = captureDate
    self.phassetLink = phassetLink
    self.cloudIdentifier = cloudIdentifier
    self.allPhassetLinks = allPhassetLinks
    self.allCloudIdentifiers = allCloudIdentifiers
    self.thumbVersion = thumbVersion
  }
}

// MARK: - Sidecar

/// What an ImageSource writes when persisting per-image state. Mirrors the
/// pair `XMPSidecarStore` already round-trips to `.xmp` files.
public struct Sidecar: Sendable, Equatable, Hashable {
  public var model: AdjustmentModel
  public var culling: CullingState

  public init(model: AdjustmentModel, culling: CullingState) {
    self.model = model
    self.culling = culling
  }
}

// MARK: - SearchQuery

/// Minimal structured search envelope. Mirrors the `GET /api/search`
/// parameters from spec § 07 (q/filter/near). Free-text `q` is the only
/// required field; the rest are refinements the server understands.
public struct SearchQuery: Sendable, Equatable, Hashable, Codable {
  /// Free-text query (matches EXIF camera, keywords, place names, etc).
  public var q: String
  /// Server-side filter expression (opaque; `rating:>=4`, `flag:pick`, …).
  public var filter: String?
  /// "lat,lon,radius_km" for geo search. Opaque on the client.
  public var near: String?
  public var limit: Int?
  public var offset: Int?

  public init(
    q: String, filter: String? = nil, near: String? = nil,
    limit: Int? = nil, offset: Int? = nil
  ) {
    self.q = q
    self.filter = filter
    self.near = near
    self.limit = limit
    self.offset = offset
  }
}

// MARK: - ImageSource

/// Unified source protocol. Every concrete implementation is an `actor` —
/// calls are implicitly async from the caller's context.
public protocol ImageSource: Actor {
  /// Every asset the source can see, ordered by capture date descending
  /// (or filename when capture date is unavailable).
  func images() async throws -> [ImageRef]

  /// ~256 px thumbnail bytes (AVIF). Returns `nil` when the source has
  /// nothing to hand back yet (e.g. Indexer hasn't rendered `.maple/thumbs/`).
  func thumb(for ref: ImageRef) async throws -> Data?

  /// True when `thumb(for:)` is a few-KB network read whose cost is
  /// round-trip latency, so `ThumbnailLoader` may run many at once (#6008).
  /// False (the default) keeps it on the decode gate: a PhotoKit thumb is a
  /// CPU-bound render and encode, and SMB reads share one NAS connection.
  nonisolated var thumbnailsAreLatencyBound: Bool { get }

  /// The source's current freshness token for `ref`'s thumbnail, from its
  /// latest listing, or nil when it has none. A cached thumbnail fetched for a
  /// different token is refetched. The token never enters a file name or key.
  nonisolated func thumbToken(for ref: ImageRef) -> String?

  /// Best-effort write-back for a freshly rendered thumbnail (#2690) —
  /// called by `ThumbnailLoader`'s sourceless render-from-bytes fallback
  /// right after it produces AVIF bytes for `ref`, so a source that owns a
  /// shared/persistent thumb location (e.g. `SMBSource`'s on-share
  /// `.maple/thumbs/`) can persist them there: the NEXT session — and
  /// every other Maple client reading that same location — then hits via
  /// `thumb(for:)` instead of re-rendering. Default no-op (see the
  /// extension below) — sources with no such location (PhotoKit, plain
  /// filesystem, which already writes its own asset-relative
  /// `.maple/thumbs/` via `ThumbnailDiskCache`/`ThumbnailLoader` keyed by
  /// URL, not by source) don't need to override this. MUST NOT throw or
  /// block the caller on failure — a write-only cache miss degrades
  /// silently to "this session re-renders it next time," never to a
  /// user-visible error.
  func writeThumb(_ data: Data, for ref: ImageRef) async

  /// ~1600 px preview bytes (JPEG). Returns `nil` when not rendered yet.
  func preview(for ref: ImageRef) async throws -> Data?

  /// The same tier, classified for a caller that retries (#5432). The
  /// default maps `preview(for:)`: bytes, nil → not found, a throw →
  /// transient. `CloudSource` overrides it to surface the server's 202
  /// "indexing" + `Retry-After` reply.
  func previewOutcome(for ref: ImageRef) async -> PreviewFetchOutcome

  /// Full RAW bytes for the Rust decode pipeline.
  func rawBytes(for ref: ImageRef) async throws -> Data

  /// Persist a sidecar. Atomic on file sources (temp + rename); an API
  /// PUT on CloudSource. Throws if the source is read-only.
  func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws

  /// Structured/full-text search. Returns `nil` when the source cannot
  /// search at all (filesystem, SMB, PhotoKit without a local index);
  /// returns `.some([])` when it can search but found nothing.
  func search(_ query: SearchQuery) async throws -> [ImageRef]?
}

// MARK: - ImageSource default write-back

extension ImageSource {
  /// Default no-op — see the protocol requirement's doc comment. Only
  /// `SMBSource` overrides this today.
  public func writeThumb(_ data: Data, for ref: ImageRef) async {}

  public nonisolated var thumbnailsAreLatencyBound: Bool { false }

  public nonisolated func thumbToken(for ref: ImageRef) -> String? { nil }

  public func previewOutcome(for ref: ImageRef) async -> PreviewFetchOutcome {
    do {
      guard let data = try await preview(for: ref) else { return .notFound(reason: "no preview") }
      return .data(data)
    } catch {
      return PreviewFetchOutcome.classify(error: error)
    }
  }
}

// MARK: - ImageSourceError

public enum ImageSourceError: Error, LocalizedError {
  case readOnly(String)
  case notFound(String)
  case unsupported(String)

  public var errorDescription: String? {
    switch self {
    case .readOnly(let s): return "Source is read-only: \(s)"
    case .notFound(let s): return "Not found: \(s)"
    case .unsupported(let s): return "Operation not supported by this source: \(s)"
    }
  }
}
