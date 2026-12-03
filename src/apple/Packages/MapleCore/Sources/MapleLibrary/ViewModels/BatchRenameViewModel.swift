// BatchRenameViewModel.swift — view model for the Batch Rename sheet
// (#2641, design doc § "Rename" — batch). Holds a snapshot of the selected
// assets and renders a live before→after preview through the shared
// `raw-core` template engine (`FilenameTemplateEngine`).
//
// Split across three files, each a self-contained concern:
//   • BatchRenameViewModel.swift (this file) — routing/collision/item
//     types, the class's stored state + init, `canApply`, and the preview
//     dispatcher (`refreshPreview`) + shared name helpers.
//   • BatchRenameViewModel+CaptureDates.swift — the EXIF capture-date
//     cache (`captureDateReader`'s consumers): resolved off the main
//     actor, once, only when the template needs `{date:...}`. See that
//     file's header for the full reasoning.
//   • BatchRenameViewModel+Apply.swift — `apply()` and its two
//     per-source-kind paths (Filesystem / SMB), applied
//     SEQUENTIALLY — a shared-destination template can collide with itself
//     mid-batch, not only with a pre-existing file, so each item must see
//     the PREVIOUS item's already-applied result before it renders/
//     resolves its own collision. Matches `library/batch-rename.ts`'s
//     contract exactly (its doc comment explains why `Promise.all` is
//     never used there; the same reasoning is why those apply loops are
//     plain sequential `for` loops, never a `TaskGroup`).
//
// Routes by source kind, mirroring the single-asset rename ticket (#2638):
//   • Filesystem — `LocalFileOperations.relocate`, one call per asset.
//   • SMB        — `SMBSource.renameAsset`, one call per asset.
//   • PhotoKit   — `.unsupported(reason)`, surfaced
//     inline per item rather than a silent no-op (design doc: "PhotoKit →
//     not supported — UI disables/explains").
//
// A `BatchRenameViewModel` is constructed against ONE routing decision for
// the whole selection: a Browse multi-select is always drawn from a single
// `browseVM.currentSource`, so the assets it carries share one source kind
// in every real call site. Per-asset fallbacks below (an SMB asset with no
// id) still degrade that one asset to
// `.failed` rather than crashing the whole batch — defensive, not load-
// bearing for the common path.

import Foundation

// MARK: - Routing

/// How this batch's assets will be renamed. Decided once, from the
/// selection's shared source kind — see the file header.
public enum BatchRenameRouting: Equatable, Sendable {
  case filesystem
  case smb
  /// The source renames its own files (`SourceFileOperations`).
  case source
  /// PhotoKit has no user-writable path, or the assets aren't routable
  /// (mixed/empty selection). `String` is the user-facing reason.
  case unsupported(String)
}

// MARK: - Collision policy

/// The batch-rename collision choices surfaced in the sheet. `.autoSuffix`
/// and the API's `"keep-both"` are, per `fs/relocate.ts`'s own doc comment,
/// "the exact same suffixing" — offering both as separate UI choices would
/// only be two buttons for one behavior, so this sheet exposes the three
/// behaviors that actually differ.
public enum BatchRenameCollisionChoice: String, CaseIterable, Identifiable, Hashable, Sendable {
  case autoSuffix
  case skip
  case replace

  public var id: String { rawValue }

  public var label: String {
    switch self {
    case .autoSuffix: return "Keep Both (auto-number)"
    case .skip: return "Skip"
    case .replace: return "Replace"
    }
  }

  /// `LocalFileOperations`/`SMBFileOperations.relocate`'s equivalent.
  /// `.skip` maps to `.fail` — those engines have no native "skip and
  /// keep going" mode, so the apply loop below catches
  /// `FileOperationError.destinationExists` and turns it into a skipped
  /// result instead of a failure exactly when the user chose `.skip`.
  var localPolicy: CollisionPolicy {
    switch self {
    case .autoSuffix: return .autoSuffix
    case .skip: return .fail
    case .replace: return .replace
    }
  }
}

// MARK: - Preview / apply item shapes

public struct BatchRenamePreviewItem: Identifiable, Equatable, Sendable {
  public let id: AssetRef.ID
  public let oldFilename: String
  public var newFilename: String?
  public var error: String?
  /// True when an EARLIER item in this same preview rendered the
  /// identical name — a self-colliding template, surfaced before the
  /// user ever applies it (matches the API preview's `duplicate` field).
  public var duplicate: Bool = false

  public init(
    id: AssetRef.ID, oldFilename: String, newFilename: String? = nil, error: String? = nil,
    duplicate: Bool = false
  ) {
    self.id = id
    self.oldFilename = oldFilename
    self.newFilename = newFilename
    self.error = error
    self.duplicate = duplicate
  }
}

public enum BatchRenameItemOutcome: Equatable, Sendable {
  case renamed(newFilename: String)
  case skipped(reason: String)
  case failed(String)
}

public struct BatchRenameApplyResult: Identifiable, Equatable, Sendable {
  public let id: AssetRef.ID
  public let oldFilename: String
  public let outcome: BatchRenameItemOutcome

  public init(id: AssetRef.ID, oldFilename: String, outcome: BatchRenameItemOutcome) {
    self.id = id
    self.oldFilename = oldFilename
    self.outcome = outcome
  }
}

// MARK: - BatchRenameViewModel

@MainActor
@Observable
public final class BatchRenameViewModel: Identifiable {

  /// Snapshotted selection (immutable after init), in the order the user
  /// selected/the grid presented them — this order IS the `{n}` sequence
  /// order and the self-collision order, so it must never be re-sorted.
  public let assets: [AssetRef]
  public let routing: BatchRenameRouting

  /// Live SMB source for `.smb` routing. `nil` for every other routing.
  /// `internal` (not `private`) so `BatchRenameViewModel+Apply.swift` can
  /// read it.
  let smbSource: SMBSource?
  /// The source that carries out a `.source` batch. `nil` for every other routing.
  let fileOperations: (any SourceFileOperations)?

  public var template: String = "{original}.{ext}"
  public var sequenceStart: Int = 1
  public var sequencePadWidth: Int = 0
  public var collision: BatchRenameCollisionChoice = .autoSuffix

  public internal(set) var preview: [BatchRenamePreviewItem]
  public private(set) var isPreviewing = false
  /// Counts preview refreshes, so only the latest one publishes.
  private var previewGeneration: UInt64 = 0
  public internal(set) var isApplying = false
  public internal(set) var applyResults: [BatchRenameApplyResult]?

  /// Per-asset EXIF `DateTimeOriginal` (verbatim wire format), populated
  /// lazily by `ensureCapturedAtCacheIfNeeded`
  /// (`BatchRenameViewModel+CaptureDates.swift`) — see that method's doc
  /// for why this is a one-time, off-main-actor pass rather than a
  /// per-keystroke disk read. A present key with a `nil` value means
  /// "resolved, no EXIF date"; an absent key means "not yet resolved."
  /// `internal` so the CaptureDates extension file can read/write it.
  var capturedAtCache: [AssetRef.ID: String?] = [:]
  /// `true` once `ensureCapturedAtCacheIfNeeded` has run its one resolve
  /// pass over `assets` — guards against re-running it on a later
  /// `refreshPreview()` once a date token has ever appeared in the
  /// template. `assets` is a fixed snapshot for this view model's
  /// lifetime, so ONE pass permanently covers every asset; there is never
  /// a reason to re-resolve. `internal` for the same reason as
  /// `capturedAtCache`.
  var capturedAtCachePopulated = false

  /// Reads a file-backed asset's EXIF `DateTimeOriginal` for the
  /// `{date:FORMAT}` token. `@Sendable` and swappable (not just for
  /// tests — any future caller that wants a different resolution
  /// strategy can inject one) because `ensureCapturedAtCacheIfNeeded`
  /// calls it from inside a `TaskGroup`, off the main actor. Defaults to
  /// `ImageMetadataReader.readRawCaptureDateStrings` — a metadata-only
  /// `ImageIO` read, no RAW decode.
  public var captureDateReader: @Sendable (URL) -> String? = { url in
    ImageMetadataReader.readRawCaptureDateStrings(from: url).dateTimeOriginal
  }

  public init(
    assets: [AssetRef],
    routing: BatchRenameRouting,
    smbSource: SMBSource? = nil,
    fileOperations: (any SourceFileOperations)? = nil
  ) {
    self.assets = assets
    self.routing = routing
    self.smbSource = smbSource
    self.fileOperations = fileOperations
    self.preview = assets.map {
      BatchRenamePreviewItem(id: $0.id, oldFilename: $0.fullFilename)
    }
  }

  /// `false` while the routing is unsupported, the selection is empty, or
  /// the current preview has nothing renamable — drives the sheet's Apply
  /// button.
  public var canApply: Bool {
    guard !assets.isEmpty else { return false }
    guard !hasUnsafeExtension else { return false }
    guard case .unsupported = routing else {
      return preview.contains { $0.newFilename != nil && $0.error == nil }
    }
    return false
  }

  // MARK: - Preview

  /// Re-render every item's preview from the current `template` /
  /// `sequenceStart` / `sequencePadWidth`. Cheap enough to call on every
  /// keystroke for Filesystem/SMB (pure string logic; the one disk-I/O
  /// cost — EXIF capture-date resolution — is paid at most ONCE per
  /// view model, off the main actor, and only when the template actually
  /// uses `{date:...}`, via `ensureCapturedAtCacheIfNeeded`).
  public func refreshPreview() async {
    guard !assets.isEmpty else { return }
    previewGeneration &+= 1
    let generation = previewGeneration
    isPreviewing = true
    let validated = await validatedPreview(for: sourceBatch)
    // A refresh started later owns the preview: an answer that arrives after
    // it, from a source that took longer, must not replace what it showed.
    guard generation == previewGeneration else { return }
    preview = validated
    isPreviewing = false
  }

  /// The preview of `batch` with the extension check applied. `apply()`
  /// renames from exactly what this returns, for the batch it was given.
  func validatedPreview(for batch: SourceRenameBatch) async -> [BatchRenamePreviewItem] {
    await renderedPreview(for: batch).map { item in
      guard let name = item.newFilename, Self.changesExtension(from: item.oldFilename, to: name)
      else { return item }
      var unsafe = item
      unsafe.error = Self.extensionSafetyError
      return unsafe
    }
  }

  /// Supersedes any refresh in flight and shows `validated`, unless a
  /// refresh started since has already replaced it.
  func publishApplied(_ validated: [BatchRenamePreviewItem], generation: UInt64) {
    guard generation == previewGeneration else { return }
    preview = validated
    isPreviewing = false
  }

  func supersedePreviewRefreshes() -> UInt64 {
    previewGeneration &+= 1
    return previewGeneration
  }

  private func renderedPreview(for batch: SourceRenameBatch) async -> [BatchRenamePreviewItem] {
    switch routing {
    case .unsupported(let reason):
      return assets.map {
        BatchRenamePreviewItem(id: $0.id, oldFilename: $0.fullFilename, error: reason)
      }
    case .source:
      return await sourcePreview(batch)
    case .filesystem, .smb:
      // Populated (if needed at all) and fully AWAITED before
      // rendering below — the preview is never computed against a
      // half-resolved cache, so it can't show a stale/wrong date for
      // some assets and a correct one for others within one render.
      await ensureCapturedAtCacheIfNeeded(for: batch.template)
      return Self.renderLocalPreview(
        assets: assets, template: batch.template,
        sequenceStart: batch.sequenceStart, sequencePadWidth: batch.sequencePadWidth,
        capturedAtCache: capturedAtCache)
    }
  }

  static let extensionSafetyError =
    "Keep the original photo extension in the rename template (for example, .{ext})."

  var hasUnsafeExtension: Bool { Self.hasUnsafeExtension(in: preview) }

  static func hasUnsafeExtension(in preview: [BatchRenamePreviewItem]) -> Bool {
    preview.contains {
      guard let name = $0.newFilename else { return false }
      return changesExtension(from: $0.oldFilename, to: name)
    }
  }

  static func changesExtension(from original: String, to candidate: String) -> Bool {
    let originalExtension = (original as NSString).pathExtension
    guard !originalExtension.isEmpty else { return false }
    return (candidate as NSString).pathExtension.lowercased() != originalExtension.lowercased()
  }

  // MARK: - Helpers

  /// `fullFilename` moved to `AssetRenameFilename.swift` — shared with
  /// every other rename surface (Info panel, Browse grid).

  static func splitStemExt(_ filename: String) -> (stem: String, ext: String) {
    let ns = filename as NSString
    let ext = ns.pathExtension
    let stem = ext.isEmpty ? filename : ns.deletingPathExtension
    return (stem, ext)
  }
}
