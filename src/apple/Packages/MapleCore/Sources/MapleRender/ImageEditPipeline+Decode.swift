import CoreImage
import Foundation
import Metal
import os

private let logger = Logger(subsystem: "app.justmaple.aperture", category: "ImageEditPipeline")

extension ImageEditPipeline {
  // MARK: Decode (cached path)

  /// Decode the RAW into a neutral CIImage via the Rust FFI. Call once per
  /// asset open; cache the result in `EditSession` so slider ticks skip the
  /// decode entirely.
  ///
  /// `quality` defaults to `.preview` (half-res quad demosaic) — the
  /// interactive editor doesn't need the parity-gated path, and 4× fewer
  /// pixels through 15+ stages turns a 100 MP RAW's cold decode from
  /// minutes into seconds. `MapleExporter` passes `.full` for bake-out.
  ///
  /// Security scope is claimed on the asset URL and its parent folder for
  /// the duration of the FFI call — the Rust decoder mmaps the file and
  /// without an active scope the read fails on sandboxed builds.
  nonisolated public func decode(
    asset: AssetRef,
    quality: PipelineRenderer.Quality = .preview
  ) async -> CIImage? {
    let imageData: MapleImageData
    do {
      if let url = asset.primaryURL {
        // Scope claim MUST be on the bookmark-resolved ancestor URL
        // — `url.deletingLastPathComponent()` is a plain path URL
        // with no scope token and `startAccessing` silently no-ops,
        // so the Rust FFI's `std::fs::read(path)` would hit EPERM
        // under the sandbox. `asset.scopeParentURL` is populated by
        // `FilesystemSource` / `BrowseViewModel.currentScopeRoot`.
        let scope = asset.scopeParentURL ?? url.deletingLastPathComponent()
        let accessing = scope.startAccessingSecurityScopedResource()
        defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
        imageData = try PipelineRenderer.render(
          rawPath: url,
          xmpPath: nil,
          quality: quality
        )
      } else if let provider = asset.bytesProvider {
        let bytes = try await provider()
        let hint = asset.hintExtension ?? ""
        imageData = try PipelineRenderer.render(
          rawBytes: bytes,
          hint: hint,
          xmpPath: nil,
          quality: quality
        )
      } else {
        return nil
      }
    } catch {
      logger.error(
        "decode failed for \(asset.displayName, privacy: .public): \(error.localizedDescription, privacy: .public)"
      )
      return nil
    }
    return ciImage(from: imageData, phase: .refine)
  }

  // MARK: Decode (scene-linear path — Plan 1 FFI split)

  /// Decode the RAW into a Rec.2020 fp16 scene-linear CIImage via the
  /// new Rust FFI. Used by the FFI-split path (Plan 1) — the buffer is
  /// pre-AgX, pre-Rec.2020->sRGB, so callers must apply a view transform
  /// before display. Tagged `extendedLinearITUR_2020` so CoreImage
  /// applies the correct primaries-to-working-space matrix on read.
  ///
  /// ⚠️ Auto Profile contract (#871 × #927 — see #1174): under
  /// `Profile.auto` (the default) the FFI develops this buffer with
  /// auto-exposure forced **Off** whenever the file's embedded preview is
  /// extractable, because the fitted Auto Profile cube owns the entire
  /// scene→JPEG brightness re-anchor. Since #927 made extraction work
  /// in-process, that is effectively *every* preview-bearing RAW — so a
  /// display render built from this buffer is only brightness-correct if
  /// the caller also passes `AutoProfileLUT.shared.filter(...)` into
  /// `processSceneLinear(profileLUT:)` (as `EditSession` does), or pins
  /// `profileOverride: .neutral` here to keep auto-exposure in the
  /// decode. Rendering the Auto buffer without the cube comes out too
  /// dark by roughly the AE anchor gain (typically 2–3×).
  /// Decoded scene-linear data including the pixel buffer and the per-camera
  /// noise profile + ISO needed by the adaptive NR stage. The noise profile
  /// and ISO survive the decode→render hand-off via `DecodedSnapshot` so the
  /// live-preview chain has the real per-image values rather than zeros.
  public struct SceneLinearDecodeResult: Sendable {
    public let image: CIImage
    public let noiseProfile: [Float]?
    public let iso: UInt32
    /// Decode-exported WB slider frame (#1781); `nil` when the source carries
    /// no frame. The per-tick chains and the As-Shot seed use its numbers.
    public let wbFrame: WbSliderFrame?
    /// Decode-exported auto-exposure gain (#1167/#2070), never optional (see
    /// `MapleSceneLinearImageData.aeGain`); `NativeDetailRenderer` threads
    /// the SAME gain into a deep-zoom / native-detail tile.
    public let aeGain: Float
    public let whitesAnchorEv: Float
    public let nrSamplingScale: Float
    /// See `MapleSceneLinearImageData.nrGridOrigin` (#6246).
    public let nrGridOrigin: SIMD2<Int32>
    /// Whether this RAW carries lens-correction opcodes at all, and
    /// whether the CA/distortion sliders specifically are inert
    /// (#2231, #3189) — see `MapleSceneLinearImageData`'s matching doc
    /// comments. Survives the decode→render hand-off via
    /// `DecodedSnapshot` so the lens-correction inspector panel can
    /// disable/hide itself and grey the CA/distortion sliders without
    /// re-decoding.
    public let hasLensCorrections: Bool
    public let lensCorrectionCaInert: Bool
    public let lensCorrectionDistortionInert: Bool
    public let cameraSupport: RawCameraSupport?
    /// The sized decode's refine base (#5381); `nil` on every other path.
    public var captureBase: CaptureBase? = nil
  }

  nonisolated public func decodeSceneLinear(
    asset: AssetRef,
    quality: PipelineRenderer.Quality = .preview,
    xmpPath: URL? = nil,
    profileOverride: Profile? = nil,
    autoExposureOverride: AutoExposureMode? = nil,
    cancel: CancelFlag? = nil
  ) async -> SceneLinearDecodeResult? {
    let imageData: MapleSceneLinearImageData
    do {
      try Task.checkCancellation()
      if let url = asset.primaryURL {
        let scope = asset.scopeParentURL ?? url.deletingLastPathComponent()
        let accessing = scope.startAccessingSecurityScopedResource()
        defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
        imageData = try PipelineRenderer.renderSceneLinear(
          rawPath: url, xmpPath: xmpPath, quality: quality,
          profileOverride: profileOverride, autoExposureOverride: autoExposureOverride,
          cancel: cancel
        )
      } else if let provider = asset.bytesProvider {
        let bytes = try await provider()
        try Task.checkCancellation()
        let hint = asset.hintExtension ?? ""
        imageData = try PipelineRenderer.renderSceneLinear(
          rawBytes: bytes, hint: hint, xmpPath: xmpPath, quality: quality,
          profileOverride: profileOverride, autoExposureOverride: autoExposureOverride,
          cancel: cancel
        )
      } else {
        return nil
      }
    } catch is CancellationError {
      // Cancellation during source I/O is a dropped request, never a
      // reason to retry the same RAW at an unbounded resolution.
      return nil
    } catch PipelineError.cancelled {
      // #951: a superseding decode cancelled this one. Not an error —
      // drop quietly (debug, not error) so a normal supersession during
      // a cold open isn't logged as a failure.
      logger.debug(
        "decodeSceneLinear cancelled for \(asset.displayName, privacy: .public) (superseded)")
      return nil
    } catch {
      logger.error(
        "decodeSceneLinear failed for \(asset.displayName, privacy: .public): \(error.localizedDescription, privacy: .public)"
      )
      return nil
    }
    return Self.sceneLinearResult(imageData)
  }

  // MARK: Decode (scene-linear sized — Plan 1 v2 viewport-sized FFI)

  /// Sized scene-linear decode — runs the new Rust FFI sized entry,
  /// returning a Rec.2020 fp16 CIImage at (or below) `targetSize`.
  /// Per ticket 06 § Product Requirements 1, 2: the editor's first
  /// Rust-backed open routes here when `previewSize` is known. The
  /// returned CIImage's extent fits within `targetSize` (preserving
  /// aspect, never upscaling).
  ///
  /// `quality` defaults to `.preview` (half-res quad demosaic, the
  /// original ticket 06 contract) — callers that need a target beyond
  /// what `.preview` can deliver (roughly half the sensor's native long
  /// edge) must pass `.full`/`.amaze` explicitly; `.preview` silently
  /// caps its own output rather than honouring a larger `targetSize`
  /// (#2143 — see `ImageEditPipeline.refineDecodeQuality`, the refine
  /// call site's escalation decision).
  nonisolated public func decodeSceneLinearSized(
    asset: AssetRef,
    targetSize: CGSize,
    xmpPath: URL? = nil,
    quality: PipelineRenderer.Quality = .preview,
    profileOverride: Profile? = nil,
    autoExposureOverride: AutoExposureMode? = nil,
    cancel: CancelFlag? = nil
  ) async -> SceneLinearDecodeResult? {
    // Per ticket 06 § Product Requirements 2, the long edge of the
    // requested target is the cap; pixel-accurate sizing happens in
    // Rust. Conservative fallback if `targetSize` is degenerate
    // (zero/negative): see `fastPhaseFallbackLongEdge` (the shared
    // 2 MP ≈ 1500 px cap).
    let longEdge: UInt32 = {
      let w = max(1, Int(targetSize.width.rounded()))
      let h = max(1, Int(targetSize.height.rounded()))
      let le = max(w, h)
      if le <= 0 { return UInt32(Self.fastPhaseFallbackLongEdge) }
      return UInt32(le)
    }()
    let imageData: MapleSceneLinearImageData
    do {
      try Task.checkCancellation()
      if let url = asset.primaryURL {
        let scope = asset.scopeParentURL ?? url.deletingLastPathComponent()
        let accessing = scope.startAccessingSecurityScopedResource()
        defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
        imageData = try PipelineRenderer.renderSceneLinearSized(
          rawPath: url, xmpPath: xmpPath,
          quality: quality, maxLongEdge: longEdge,
          profileOverride: profileOverride, autoExposureOverride: autoExposureOverride,
          cancel: cancel
        )
      } else if let provider = asset.bytesProvider {
        let bytes = try await provider()
        try Task.checkCancellation()
        let hint = asset.hintExtension ?? ""
        imageData = try PipelineRenderer.renderSceneLinearSized(
          rawBytes: bytes, hint: hint, xmpPath: xmpPath,
          quality: quality, maxLongEdge: longEdge,
          profileOverride: profileOverride, autoExposureOverride: autoExposureOverride,
          cancel: cancel
        )
      } else {
        return nil
      }
    } catch is CancellationError {
      // Cancellation during source I/O is a dropped request, never a
      // reason to retry the same RAW at an unbounded resolution.
      return nil
    } catch PipelineError.cancelled {
      // #951: superseded mid-decode. Drop quietly and do NOT fall back to
      // the unsized path — the fallback would either be cancelled too
      // (same flag) or, worse, re-decode the abandoned image at full
      // resolution. Returning nil routes to the stale/dropped path.
      logger.debug(
        "decodeSceneLinearSized cancelled for \(asset.displayName, privacy: .public) (superseded)")
      return nil
    } catch {
      logger.error(
        "decodeSceneLinearSized failed for \(asset.displayName, privacy: .public): \(error.localizedDescription, privacy: .public). Falling back to unsized scene-linear path."
      )
      // Ticket 06 § Product Requirements 3: existing whole-preview
      // path remains available as a fallback when the sized path
      // fails. The unsized scene-linear entry from Task 4 is the
      // right fallback (matched color domain); the legacy display-
      // encoded path would mismatch the rest of `processSceneLinear`.
      // Forward the cancel flag so the fallback is still interruptible,
      // and the caller's requested quality so a degraded network/disk
      // read doesn't ALSO silently degrade the demosaic.
      return await decodeSceneLinear(
        asset: asset, quality: quality, xmpPath: xmpPath,
        profileOverride: profileOverride, autoExposureOverride: autoExposureOverride, cancel: cancel
      )
    }
    return Self.sceneLinearResult(imageData)
  }
}
