// AssetRef.swift — source-agnostic asset reference.
//
// Split from EditSession.swift (issue #120) so `EditSession` only holds
// live editing state. `AssetRef` is the universal contract between
// EditSession, the rendering pipeline, and every source adapter
// (FilesystemSource, PhotoKitSource, SMBSource, CloudSource).
//
// Two shapes:
//   • File-backed — `primaryURL` set, pipeline reads from disk.
//   • Bytes-backed — `primaryURL` nil, `bytesProvider` returns RAW bytes
//     on demand for PhotoKit / Self-Hosted assets.

import Foundation
import MapleCloudKit

// MARK: - CatalogRef

/// Cloud catalog identity for a Self-Hosted asset — everything the info pane
/// needs to (a) fetch the rich server-side detail and (b) reveal the asset's
/// containing folder in browse, without overloading `stableID` (which is the
/// thumbnail-cache key and must stay `fs:<absPath>` for `CloudSource`).
///
/// `nil` on `AssetRef` for filesystem and PhotoKit assets — those reveal via
/// `primaryURL` and have no server detail to fetch. Plain data only (no app
/// types) so it can live in MapleCore alongside `AssetRef`.
public struct CatalogRef: Hashable, Sendable {
  /// Canonical (registry-key) server URL — the same value the sidebar's
  /// `.cloudLibrary` selection and `loadCloudLibrary(serverID:…)` use, NOT
  /// the local-network-resolved `effectiveURL`.
  public let serverID: URL
  /// Library-root folder ObjectId (`SearchAsset.folder_id`).
  public let folderID: String
  /// Server-side absolute path of the asset (`SearchAsset.abs_path`). Its
  /// parent directory is the reveal target; also shown as the "Path" row.
  public let absPath: String
  /// `slug:relPath` unified address used to fetch the detail DTO via
  /// `GET /api/assets/by-address`. `nil` when the server response predates
  /// the field (the detail fetch then degrades to hidden rather than 400).
  public let address: String?
  /// The listed original's size and mtime. A recently staged copy of the
  /// original is reused only while this matches, so a different photo later
  /// listed at the same path is downloaded fresh. `nil` when the listing
  /// carried neither.
  public let originalStamp: String?

  public init(
    serverID: URL, folderID: String, absPath: String, address: String?,
    originalStamp: String? = nil
  ) {
    self.serverID = serverID
    self.folderID = folderID
    self.absPath = absPath
    self.address = address
    self.originalStamp = originalStamp
  }
}

extension FsImageEntry {
  public var originalStamp: String { "\(size)|\(mtime)" }
}

extension SearchAsset {
  public var originalStamp: String? {
    guard let size, let mtime else { return nil }
    return "\(size)|\(mtime)"
  }
}

// MARK: - AssetRef

/// Lightweight reference to a source asset.
///
/// For filesystem-shaped sources (`FilesystemSource`, `SMBSource`, Files.app)
/// `primaryURL` is set and the Rust pipeline reads from disk. For sources
/// that only hand out bytes (`PhotoKitSource`, `CloudSource`)
/// `primaryURL` is `nil` and `bytesProvider` must be set to a closure that
/// fetches the full RAW bytes on demand; the pipeline then calls
/// `PipelineRenderer.render(rawBytes:hint:)`.
///
/// `AssetRef` identity is a UUID minted per session so the Browse grid can
/// diff rows — it is not a content hash.
public struct AssetRef: Identifiable, Sendable, Equatable, Hashable {
  /// On-demand bytes fetch for sourceless assets. Typed as an async
  /// `@Sendable` closure so EditSession can call it from an actor hop.
  public typealias BytesProvider = @Sendable () async throws -> Data

  /// Bytes received so far and the file's size when the source knows it.
  public typealias OriginalFileProgress = @Sendable (_ received: Int64, _ total: Int64?) -> Void

  /// Stream an original to an owned temporary destination for drag-out,
  /// without loading the entire RAW or video into memory. A remote source
  /// reports its transfer through the second argument.
  public typealias OriginalFileWriter =
    @Sendable (URL, @escaping OriginalFileProgress) async throws -> Void

  /// On-demand DISPLAY-PREVIEW fetch for sourceless assets — the 1280 px
  /// tier, not the full RAW `BytesProvider` returns. Classified rather than
  /// `Data?` (#5432) so a Preview page can retry an "indexing" or transient
  /// answer and stop on "not found" (`ImageSource.previewOutcome(for:)`).
  public typealias DisplayPreviewProvider = @Sendable () async -> PreviewFetchOutcome

  public let id: UUID
  /// Filesystem URL of the RAW file. `nil` for PhotoKit / self-hosted
  /// assets that live behind an opaque identifier.
  public let primaryURL: URL?
  /// Display name. Derived from `primaryURL` when available; callers that
  /// construct URL-less refs should pass one explicitly.
  public let displayNameOverride: String?
  /// Best-effort RAW extension (without dot, e.g. "dng") for sourceless
  /// assets. Ignored when `primaryURL` is non-nil.
  public let hintExtension: String?
  /// Closure used to fetch bytes on demand. `nil` means the asset lives on
  /// disk at `primaryURL`.
  public let bytesProvider: BytesProvider?
  public let originalFileWriter: OriginalFileWriter?
  /// Closure used to fetch this asset's display-sized preview on demand
  /// (#2385). Set by adapters that build refs for a MIXED list, where the
  /// caller's one ambient `ImageSource` is only ever correct for a single
  /// asset in that list: the unified Timeline's iPhone Preview sibling list
  /// spans several Maple Cloud servers, and a preview request sent to the
  /// wrong server 404s (`CloudSource` resolves the path from `ImageRef.id`,
  /// which is machine-specific `fs:<abs_path>`). This is the display tier's
  /// counterpart to `bytesProvider` — both close over the asset's OWN
  /// source, so both are correct regardless of the ambient one.
  ///
  /// `nil` (the default) means "resolve from the ambient source," which is
  /// unchanged for every construction site that doesn't opt in.
  public let displayPreviewProvider: DisplayPreviewProvider?
  /// Stable cross-session identifier used as the thumbnail cache key and
  /// the deep-link resolution target (`maple://image/{id}`).
  ///
  /// For filesystem-backed assets (`AssetRef(url:)`) this is set to
  /// `url.path` so deep links can navigate to a local file by absolute path
  /// without any additional index lookup.
  ///
  /// For sourceless assets (PhotoKit, SelfHosted) this is the upstream
  /// `ImageRef.id` — a BLAKE3 maple:id hex string from the Bun API, or a
  /// PHAsset `localIdentifier`.
  public let stableID: String?
  /// Capture date supplied by the owning source, without fetching original bytes.
  public let captureDate: Date?

  /// Bookmark-resolved ancestor URL that grants security-scoped access to
  /// `primaryURL`. Set when the asset originated from a filesystem walk
  /// rooted at a security-scoped bookmark (user picked the folder via the
  /// system picker, or we resolved it from a persisted bookmark). Wrapping
  /// the Rust FFI read in a `startAccessingSecurityScopedResource` bracket
  /// on THIS URL — not on a path-reconstructed `deletingLastPathComponent()`
  /// — is what makes sandboxed reads actually succeed. See Port 1 notes.
  public var scopeParentURL: URL?

  /// Explicit backend tag set by the source adapter that constructed this
  /// ref (#2299). Exists because a single ambient `ImageSource` cannot
  /// correctly route every asset in a MIXED list — the unified Timeline
  /// (`AllSourcesTimelineViewModel`) interleaves PhotoKit-local cells with
  /// cloud cells from several different Maple Cloud servers in one
  /// `[AssetRef]`, so "does the caller's one ambient source happen to be a
  /// `PhotoKitSource`" is only ever correct for a single-source list (the
  /// normal PhotoKit-filter browse). `PreviewViewVM.thumbnailSource`
  /// consults this FIRST, before falling back to the ambient-source check,
  /// so a PhotoKit ref resolves to `.photoKit(localID:)` even when the
  /// ambient source is nil or belongs to a different asset in the same
  /// list. `nil` (the default) means "resolve from the ambient source /
  /// `primaryURL`," which is unchanged for every construction site that
  /// doesn't opt in.
  public enum ThumbnailProvenance: Sendable, Equatable, Hashable {
    /// PHAsset-backed (no filesystem URL, no server). Must resolve via
    /// `ThumbnailSource.photoKit(localID:)`.
    case photoKit
    /// Maple Cloud-backed, tagged with the OWNING server. Not consulted
    /// by `thumbnailSource` (cloud refs already resolve via their own
    /// `bytesProvider` regardless of the ambient source) — read instead
    /// by `AppShell.ensureSession` when this ref becomes the shown
    /// Preview asset, so its `EditSession` gets a real
    /// `CloudSidecarStore` for the asset's ACTUAL server. A mixed
    /// multi-server sibling list has no single ambient server to fall
    /// back on the way a single-library flow does.
    case cloud(server: URL)
    /// SMB (network share)-backed (#2674). No filesystem URL (the Rust
    /// decoder can't open an `smb://` URL — `SMBSource.images()` leaves
    /// `url` nil deliberately) and no server-issued asset id the way
    /// Cloud has. Unlike `.cloud`, this carries no associated identity:
    /// resolving a sidecar store needs a LIVE, already-authenticated
    /// `SMB2Manager` connection (not a fresh per-request client the way
    /// Cloud's stateless HTTP is), so `ensureSession` resolves it via
    /// the CONNECTED `SMBSource` actor the browse session already holds
    /// (`BrowseViewModel.currentSource`) at the moment this ref's
    /// session is created — mirroring `.photoKit`'s "resolve via the
    /// live session-scoped backend" shape rather than `.cloud`'s
    /// value-type identity.
    case smb
  }
  public let thumbnailProvenance: ThumbnailProvenance?

  /// Cloud catalog identity (server / folder / abs path / address). Set by
  /// `prepareCloudSession` for Self-Hosted assets; `nil` for filesystem and
  /// PhotoKit assets. Powers the info pane's rich-detail fetch, the "Path"
  /// row, and the reveal-containing-folder action. See `CatalogRef`.
  public let catalog: CatalogRef?

  /// The Live Photo half this listing entry is, with its partner's filename: reported by the
  /// Self Hosted listing (#5448), derived by `LivePhotoPairing` for local folders and SMB (#5544).
  public let livePhoto: LivePhotoLink?

  /// The RAW+JPEG stack this tile stands for: the JPEG folded into this RAW's tile (#5050).
  public let stack: RawJpegStack?

  /// The listed share-relative SMB location. Content ids are shared by
  /// byte-identical copies, so SMB mutations must name the file (#4705).
  public let smbPath: String?
  /// The SMB connection that listed `smbPath`; any other connection refuses its mutations (#4987).
  public let smbSourceID: UUID?

  /// The editor's selected sibling; RAW identity and byte providers stay shared (#4063).
  public internal(set) var selectedSidecarURL: URL? = nil

  public var sidecarURL: URL? {
    selectedSidecarURL ?? primaryURL.map { SidecarPath.sidecarURL(for: $0) }
  }

  /// True iff this asset has a persistent XMP sidecar next to its primary
  /// URL. Used by the S2 Library Grid "Edited" filter chip (#628).
  ///
  /// Implementation: a single `FileManager.default.fileExists` syscall
  /// per asset — cheap enough to run on every cell during filter without
  /// the lazy-load budget concerns that priming `EditSession`s would
  /// raise. For URL-less refs (PhotoKit, network) there's no sidecar
  /// to check, so the chip never includes them — accepted for v0.1.
  /// PhotoKit edit state is tracked separately by Photos itself.
  public var hasEdits: Bool {
    guard let sidecarURL else { return false }
    return FileManager.default.fileExists(atPath: sidecarURL.path)
  }

  public var displayName: String {
    if let override = displayNameOverride, !override.isEmpty {
      return override
    }
    return primaryURL?.deletingPathExtension().lastPathComponent ?? "Untitled"
  }

  /// Explicit isRaw override set by sources that know their format ahead
  /// of bytes (PhotoKit's dataUTI, Self-Hosted's API metadata). When set,
  /// `isRaw` returns this value directly; when nil, the extension-based
  /// fallback applies.
  public let explicitIsRaw: Bool?

  /// True when this asset is a standalone video container (`.mov`, `.mp4`, …).
  ///
  /// Videos are selectable in Browse so their metadata can be edited to a
  /// `clip.mov.xmp` sidecar (#1638), but they have NO still frame for the
  /// render pipeline. Callers that open an asset for preview/render must
  /// check this and no-op (or show a placeholder) — a video must never reach
  /// the RAW decoder. URL-less refs (PhotoKit/SelfHosted) use their extension
  /// hint so remote clips can open in the player without entering decoding.
  public var isVideo: Bool {
    if let primaryURL { return SidecarPath.isVideo(primaryURL) }
    guard let hintExtension else { return false }
    return SidecarPath.videoExtensions.contains(hintExtension.lowercased())
  }

  /// True when this asset is a metadata-only "stub" image format with no
  /// realistic decode path — `eip`, `braw`, `afphoto`, `ai` (see #1835).
  /// These are indexer-eligible (filename/size/date visible in the grid)
  /// but have no thumbnail and must never reach the RAW or non-RAW
  /// decoders. URL-less refs (PhotoKit/SelfHosted) are never stub: those
  /// sources don't surface these formats through this path.
  public var isStub: Bool {
    guard let primaryURL else { return false }
    return StubExtensions.all.contains(primaryURL.pathExtension.lowercased())
  }

  /// True when this asset is a standalone audio file — `mp3`, `wav`,
  /// `m4a`, `aac` (see #1835). A wholly new asset category: same
  /// metadata-only treatment as `isStub` — no thumbnail, no decode
  /// attempt. URL-less refs are never audio.
  public var isAudio: Bool {
    guard let primaryURL else { return false }
    return AudioExtensions.all.contains(primaryURL.pathExtension.lowercased())
  }

  /// True when the asset should route through the Rust RAW decode path
  /// (rawler → DCP → demosaic → scene-linear chain). False routes through
  /// the Apple non-RAW path (`CGImageSource` → embedded ICC → scene-linear
  /// chain that skips the WB calibration / DCP / demosaic stages).
  ///
  /// Detection order:
  ///   1. `isVideo` — never RAW.
  ///   2. `isStub` / `isAudio` — metadata-only formats with no decode path
  ///      at all; never RAW.
  ///   3. `explicitIsRaw` — sources that know their format up front.
  ///   4. Extension on `primaryURL` — e.g. `dng` is RAW, `heic` is non-RAW.
  ///   5. `hintExtension` — when no URL is available.
  ///   6. Default: RAW. Maintains historical behaviour for PhotoKit/
  ///      SelfHosted refs that haven't been classified yet.
  ///
  /// `dng` is RAW even though ImageIO can also decode it — iPhone ProRAW
  /// deserves the full DCP / HSM / PTC pipeline.
  public var isRaw: Bool {
    // Videos are never RAW — short-circuit BEFORE `explicitIsRaw` and the
    // extension fallback so a clip can never route to the libraw decoder.
    // A video has no still frame; the render/open path no-ops on `isVideo`
    // (this guard is the last line of defense if a caller forgets to).
    if isVideo {
      return false
    }
    // Stub images (eip/braw/afphoto/ai) and audio (mp3/wav/m4a/aac) have
    // NO decode path at all — short-circuit before the "assume RAW"
    // fallback below would otherwise misroute them into the libraw
    // decoder. Checked before `explicitIsRaw` for the same reason video
    // is: no source should be able to force these onto the RAW path.
    if isStub || isAudio {
      return false
    }
    if let explicitIsRaw {
      return explicitIsRaw
    }
    let ext: String
    if let primaryURL {
      ext = primaryURL.pathExtension.lowercased()
    } else if let hint = hintExtension {
      ext = hint.lowercased()
    } else {
      // No URL, no hint — assume RAW so existing PhotoKit / Self-
      // Hosted RAW fixtures keep their behaviour. The non-RAW path
      // is opt-in via an explicit hint extension.
      return true
    }
    if NonRawImageExtensions.all.contains(ext) {
      return false
    }
    // Anything not in the non-RAW set (including the empty string)
    // routes through the RAW path. This covers the entire
    // RAWExtensions.all set plus formats we haven't seen yet.
    return true
  }

  /// Magic-byte sniff for the first ~16 bytes of an image. Used by
  /// PhotoKit's bytes-provider path when the source returns HEIF/JPEG
  /// without forwarding an extension hint. Returns `nil` when the
  /// signature is unrecognised — caller should fall back to extension
  /// detection (or assume RAW per the historical default).
  ///
  /// Signatures:
  ///   - JPEG: `FF D8 FF`
  ///   - PNG:  `89 50 4E 47 0D 0A 1A 0A`
  ///   - HEIF: ftyp box at offset 4 with major brand `heic`/`heix`/
  ///           `mif1`/`heim`/`heis`/`hevc`/`hevm`/`hevs`/`avif`
  public static func detectIsRaw(bytes: Data) -> Bool? {
    guard bytes.count >= 12 else { return nil }
    // JPEG magic.
    if bytes[0] == 0xFF, bytes[1] == 0xD8, bytes[2] == 0xFF {
      return false
    }
    // PNG magic.
    if bytes.count >= 8,
      bytes[0] == 0x89, bytes[1] == 0x50, bytes[2] == 0x4E, bytes[3] == 0x47,
      bytes[4] == 0x0D, bytes[5] == 0x0A, bytes[6] == 0x1A, bytes[7] == 0x0A
    {
      return false
    }
    // HEIF / HEIC — `ftyp` box at offset 4, brand at offset 8.
    let ftypBytes: [UInt8] = [0x66, 0x74, 0x79, 0x70]  // "ftyp"
    if bytes[4] == ftypBytes[0], bytes[5] == ftypBytes[1],
      bytes[6] == ftypBytes[2], bytes[7] == ftypBytes[3]
    {
      // Read 4-char brand at offset 8.
      let brand = String(bytes: bytes[8..<12], encoding: .ascii) ?? ""
      let nonRawBrands: Set<String> = [
        "heic", "heix", "mif1", "heim", "heis",
        "hevc", "hevm", "hevs", "avif",
      ]
      if nonRawBrands.contains(brand) {
        return false
      }
    }
    // Unknown signature — caller falls back.
    return nil
  }

  /// The file behind a local Timeline ref from a saved Folder (#5033), or
  /// nil for a PhotoKit ref, which has no file URL. Folder refs reach the
  /// Timeline as `MergedTimelineCell.localOnly` / `.synced` exactly like
  /// PhotoKit ones, so this is what tells the two apart.
  public init?(fileBacked ref: ImageRef) {
    guard let url = ref.url else { return nil }
    self.init(url: url, scopeParentURL: ref.scopeParentURL, captureDate: ref.captureDate)
  }

  public init(
    url: URL, scopeParentURL: URL? = nil, captureDate: Date? = nil,
    livePhoto: LivePhotoLink? = nil,
    stack: RawJpegStack? = nil
  ) {
    self.id = UUID()
    self.primaryURL = url
    self.displayNameOverride = nil
    self.hintExtension = url.pathExtension.isEmpty ? nil : url.pathExtension
    self.bytesProvider = nil
    self.originalFileWriter = nil
    self.displayPreviewProvider = nil
    self.stableID = url.path
    self.captureDate = captureDate
    self.scopeParentURL = scopeParentURL
    self.explicitIsRaw = nil
    self.thumbnailProvenance = nil
    self.catalog = nil
    self.livePhoto = livePhoto
    self.stack = stack
    self.smbPath = nil
    self.smbSourceID = nil
  }

  /// Construct an `AssetRef` for a source without a filesystem URL
  /// (PhotoKit, self-hosted API). `bytesProvider` is invoked the first time
  /// the pipeline needs RAW bytes — callers should capture the source actor
  /// weakly, not strongly, if they want the session to deinit cleanly.
  /// `stableID` is the upstream cross-session identifier used as the
  /// thumbnail cache key (e.g. an API maple:id, a PHAsset localIdentifier).
  /// `explicitIsRaw` lets the source declare the format up front (e.g.
  /// PhotoKit's dataUTI on iCloud-resident HEIF) — without it the
  /// extension fallback or the magic-byte sniff at first byte fetch
  /// classifies the asset. `thumbnailProvenance` tags the backend
  /// explicitly (#2299) for callers that build a ref for a list that mixes
  /// sources (PhotoKit + several cloud servers) and can't rely on a single
  /// ambient `ImageSource` to route it correctly. `displayPreviewProvider`
  /// is the display tier's counterpart to `bytesProvider` for those same
  /// mixed lists (#2385) — pass it whenever this ref's own source can
  /// serve a 1280 px preview, so the display tier never has to guess from
  /// the ambient source either.
  public init(
    displayName: String,
    hintExtension: String?,
    stableID: String? = nil,
    captureDate: Date? = nil,
    explicitIsRaw: Bool? = nil,
    thumbnailProvenance: ThumbnailProvenance? = nil,
    displayPreviewProvider: DisplayPreviewProvider? = nil,
    catalog: CatalogRef? = nil,
    livePhoto: LivePhotoLink? = nil,
    stack: RawJpegStack? = nil,
    smbPath: String? = nil,
    smbSourceID: UUID? = nil,
    originalFileWriter: OriginalFileWriter? = nil,
    bytesProvider: @escaping BytesProvider
  ) {
    self.id = UUID()
    self.primaryURL = nil
    self.displayNameOverride = displayName
    self.hintExtension = hintExtension
    self.bytesProvider = bytesProvider
    self.originalFileWriter = originalFileWriter
    self.displayPreviewProvider = displayPreviewProvider
    self.stableID = stableID
    self.captureDate = captureDate
    self.scopeParentURL = nil
    self.explicitIsRaw = explicitIsRaw
    self.thumbnailProvenance = thumbnailProvenance
    self.catalog = catalog
    self.livePhoto = livePhoto
    self.stack = stack
    self.smbPath = smbPath
    self.smbSourceID = smbSourceID
  }

  public static func == (lhs: AssetRef, rhs: AssetRef) -> Bool {
    lhs.id == rhs.id
  }

  public func hash(into hasher: inout Hasher) {
    hasher.combine(id)
  }

  // MARK: - Preview

  /// Sample `AssetRef` for SwiftUI `#Preview` blocks. Points at a synthetic
  /// in-memory `bytesProvider` that throws when invoked — previews never
  /// actually decode pixels, so failing the fetch is acceptable; what we
  /// need is a stable `displayName` and a non-nil identity. Issue #139.
  public static func preview(
    displayName: String = "IMG_0042.dng",
    hintExtension: String? = "dng"
  ) -> AssetRef {
    AssetRef(
      displayName: displayName,
      hintExtension: hintExtension,
      stableID: "preview-\(displayName)",
      explicitIsRaw: true,
      bytesProvider: {
        throw NSError(
          domain: "MapleCore.AssetRef.preview",
          code: -1,
          userInfo: [NSLocalizedDescriptionKey: "preview asset has no bytes"]
        )
      }
    )
  }
}
