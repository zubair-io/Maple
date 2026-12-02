// ImageSource.swift — unified source protocol per spec § 09.
//
// Three concrete implementations (FilesystemSource, SMBSource, PhotoKitSource)
// share this surface so the Browse and EditSession layers can treat any photo
// origin uniformly.
//
// Notes:
//   - Every concrete source is an `actor` so the protocol inherits `Actor`.
//     Method calls are implicitly `async` from the outside.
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
  /// `nil` for sourceless adapters (PhotoKit, SMB).
  public let scopeParentURL: URL?

  /// Capture date when known by the source. PhotoKit provides this;
  /// `FilesystemSource` provides
  /// it too (#2274) from the EXIF `DateTimeOriginal` string
  /// `LibraryIndex.LibraryEntry.dateTimeOriginal` already caches for
  /// external-rename detection (#2656) — `nil` only until that cache
  /// warms for a given file (see `ExternalRenameReconciler
  /// .syncFingerprintCache`'s per-scan warm-up cap). SMB does not provide
  /// it yet.
  public let captureDate: Date?

  public init(
    id: String,
    displayName: String,
    url: URL? = nil,
    smbPath: String? = nil,
    smbSourceID: UUID? = nil,
    scopeParentURL: URL? = nil,
    captureDate: Date? = nil
  ) {
    self.id = id
    self.displayName = displayName
    self.url = url
    self.smbPath = smbPath
    self.smbSourceID = smbSourceID
    self.scopeParentURL = scopeParentURL
    self.captureDate = captureDate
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

/// Unified source protocol. Every concrete implementation is an `actor` —
/// calls are implicitly async from the caller's context.
public protocol ImageSource: Actor {
  /// Every asset the source can see, ordered by capture date descending
  /// (or filename when capture date is unavailable).
  func images() async throws -> [ImageRef]

  /// ~256 px thumbnail bytes (AVIF). Returns `nil` when the source has
  /// nothing to hand back yet (e.g. Indexer hasn't rendered `.maple/thumbs/`).
  func thumb(for ref: ImageRef) async throws -> Data?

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

  /// Full RAW bytes for the Rust decode pipeline.
  func rawBytes(for ref: ImageRef) async throws -> Data

  /// Persist a sidecar atomically (temp + rename). Throws if the source is
  /// read-only.
  func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws

  /// The provenance every asset this source lists carries. `nil` leaves the
  /// asset to be resolved from its URL or the source on screen.
  nonisolated var listedProvenance: AssetRef.ThumbnailProvenance? { get }

  /// What this source needs to find `ref` again, attached to the listed
  /// asset as `AssetRef.hostReference`.
  nonisolated func hostReference(for ref: ImageRef) -> (any Hashable & Sendable)?

  /// A value from this source's latest listing that changes when the source's
  /// own copy of `ref`'s thumbnail changes, or nil when the source never
  /// says. A thumbnail cached for a different token is fetched again.
  ///
  /// It is not a version number. It comes from the source, never from a
  /// pipeline, app or build version. It is kept beside the cached thumbnail
  /// and never enters a file name or a cache key. Local folders, SMB shares
  /// and Photos return nil.
  nonisolated func thumbnailChangeToken(for ref: ImageRef) -> String?

  /// True when `thumb(for:)` is a small network read whose cost is the round
  /// trip, so many may run at once and an empty answer is worth asking for
  /// again. False keeps thumbnails on the decode gate: a Photos thumbnail is
  /// a render and an encode, and SMB reads share one connection.
  nonisolated var thumbnailsWaitOnNetwork: Bool { get }
}

extension ImageSource {
  public nonisolated var listedProvenance: AssetRef.ThumbnailProvenance? { nil }

  public nonisolated func hostReference(for ref: ImageRef) -> (any Hashable & Sendable)? { nil }

  public nonisolated func thumbnailChangeToken(for ref: ImageRef) -> String? { nil }

  public nonisolated var thumbnailsWaitOnNetwork: Bool { false }
}

// MARK: - ImageSource default write-back

extension ImageSource {
  /// Default no-op — see the protocol requirement's doc comment. Only
  /// `SMBSource` overrides this today.
  public func writeThumb(_ data: Data, for ref: ImageRef) async {}

  /// The preview tier, classified for a caller that retries (#5432): bytes,
  /// nil → not found, a throw → transient.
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
