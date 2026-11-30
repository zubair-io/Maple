// ImageEditPipeline.swift — scene-linear pipeline (spec § 02).
//
// Pipeline order (matches Rust `pipeline.rs:120-132`):
//   1. RAW decode → Rust scene-linear FFI (Rec.2020 f32)
//   2. The Rust per-tick scene-linear chain, in one FFI call —
//      white_balance (live − decoded delta) → scene_tone_controls →
//      tone_curves → vibrance → saturation → hsl → clarity → texture →
//      dehaze → local_adjustments → vignette → sharpen → nr_luminance →
//      nr_color → AgX → split_tone → grain
//   3. Display encode (Rec.2020 → sRGB, Oklab gamut compression + gamma)
//   4. Auto Profile cube, the last display-space op
//
// Steps 2 and 3 fuse into a single FFI round trip whenever the #661 chain
// cache would miss (`applyChainAndEncodeViaFusedFFI`).
//
// There are no hand-written Apple render kernels left. Each numbered stage
// above was once its own Metal compute kernel here; the cheap scene-linear
// nine were retired when the Rust FFI gained `apply_scene_linear_chain`,
// and #1043 (epic #925 P5b) retired the last two spatial ones — sharpen
// and nr_color — which had been running post-AgX in display-linear rather
// than at the canonical scene-linear position above. Render math now lives
// only in Rust (CPU) and WGSL (GPU). See `MetalKernels.swift`, which
// survives solely as the bundled AgX-LUT parity oracle.
//
// The legacy `applyFilters` / `process` chain that operated on AgX-baked
// sRGB u8 in the wrong working space was deleted in Plan 2 v2 v5 once
// every heavy slider stage shipped on the scene-linear path.

import CoreImage
import Foundation
import Metal
import os

private let logger = Logger(subsystem: "app.justmaple.aperture", category: "ImageEditPipeline")

// MARK: - ImageEditPipeline

/// Thread-safe pipeline that converts a RAW asset + AdjustmentModel to a CIImage.
///
/// Two-entry-point design:
///
///   • `decodeSceneLinear(asset:quality:xmpPath:)` (or its sized variant)
///     runs the Rust scene-linear FFI once per asset open and returns a
///     Rec.2020 fp16 CIImage with the asset's sidecar pre-applied at decode
///     time. EditSession caches this result so slider ticks don't re-decode.
///   • `processSceneLinear(decoded:model:targetSize:asShot:decodedAtModel:)`
///     applies the WB → tone → vibrance → saturation → clarity → texture →
///     dehaze → sharpen → NR luma → NR color → AgX chain on top of a
///     pre-decoded scene-linear CIImage. When `targetSize` is provided and
///     smaller than the decoded extent, a `CILanczosScaleTransform` pass
///     fuses in front of the chain so every intermediate runs at display
///     resolution.
public actor ImageEditPipeline {
  /// Conservative long-edge cap (px) for a fast-phase decode when the
  /// viewport target is unknown or degenerate. Per ticket 06 § Open
  /// Questions: "if previewSize is unknown at the moment decode starts,
  /// the editor may use a conservative fallback cap, for example a 2 MP
  /// long-edge-constrained preview." 2 MP ≈ 1414 px on a square; rounded
  /// to 1500. This is the single source of truth for that fallback so
  /// the sized RAW decode and the fast-phase decode-target fallback (the
  /// `decodeAndRender` nil-target guard, #785) never drift apart.
  nonisolated public static let fastPhaseFallbackLongEdge: Int = 1500

  /// Resolution the live decode runs at for a render `phase`, given the
  /// caller's requested display `targetSize` (#1637).
  ///
  /// A bounded target is honoured so the decoded scene-linear buffer never
  /// exceeds the display. A nil/degenerate target — INCLUDING the cold-open
  /// race where `CanvasMath.refinedTargetSize` is nil before the viewport
  /// seeds and the scheduler reaches `decodeAndRender(.refine, nil)` — caps to
  /// the fast fallback rather than full-res; full-res here allocated the
  /// full-sensor demosaic + GPU texture and jetsam-killed iOS on a 100 MP RAW
  /// (#1637). The live decode never needs full-res — export renders full-res
  /// via the separate `renderActor.renderForExport` path. `phase` is retained
  /// for call-site clarity; both phases cap identically today.
  ///
  nonisolated public static func decodeTarget(
    phase: RenderPhase, targetSize: CGSize?
  ) -> CGSize? {
    _ = phase
    if let targetSize {
      let longEdge = max(targetSize.width, targetSize.height)
      if longEdge.isFinite, longEdge >= 1 { return targetSize }
    }
    let cap = CGFloat(fastPhaseFallbackLongEdge)
    return CGSize(width: cap, height: cap)
  }

  /// Cap a presentation/process target at the DELIVERED decode extent
  /// (#2143). At 100% zoom the refine target can exceed what the decode
  /// actually returned; the over-ask was silently absorbed downstream —
  /// `decodedForNativeCanvas` upscaled the delivered buffer to the native
  /// canvas (coordinate normalisation, required for crop geometry, #2118)
  /// and `prescaleForDisplay` scaled it back down to the inflated target,
  /// publishing a buffer with no more true detail than the delivered
  /// source (on a 100 MP Bayer frame: a ~432 MB RGBAf16 publish carrying
  /// 6144 px of real detail). Capping at the delivered extent bounds the
  /// prescale output and the published buffer to real resolution.
  ///
  /// Deliberately keyed off the ACTUAL delivered extent
  /// (`RenderActor.DecodedSnapshot.rawResolution` — the
  /// `decoded.extent.size` before `decodedForNativeCanvas` scales it to
  /// the native canvas; it is already DISPLAY-oriented, since the sized
  /// FFI applies EXIF rotation before returning, so per-axis comparison
  /// against the display-oriented target is sound for portrait assets
  /// too), never a predicted divisor: the `.preview`
  /// half-res ceiling is CFA-dependent in raw-core
  /// (`effective_quality_divisor` — Bayer halves at Preview, but X-Trans
  /// and LinearRgb decode FULL-res), so a predicted `native/2` cap would
  /// wrongly downsample those assets. Delivered-extent capping is a no-op
  /// exactly when the decode really is full-res — which, since
  /// `refineDecodeQuality` below now escalates the refine decode itself
  /// whenever the target exceeds the `.preview` ceiling, is the common
  /// case; this cap remains as the safety net for paths that still decode
  /// at `.preview` (GPU-live, non-RAW, or a decode that undershoots for
  /// some other reason). `.zero` delivered (no decode recorded yet)
  /// passes the target through unchanged. True 1:1 native detail remains
  /// `refineNativeDetail`'s job (the tile path).
  nonisolated static func cappedToDelivered(
    _ target: CGSize, delivered: CGSize
  ) -> CGSize {
    guard delivered.width > 0, delivered.height > 0 else { return target }
    let cappedWidth = min(target.width, delivered.width)
    let cappedHeight = min(target.height, delivered.height)
    guard cappedWidth < target.width || cappedHeight < target.height else { return target }
    return CGSize(width: cappedWidth, height: cappedHeight)
  }

  /// Decode quality for a REFINE-phase sized request, given the asset's
  /// native long edge and the requested decode target's long edge (#2143).
  ///
  /// `decodeSceneLinearSized` at `.preview` (half-res quad demosaic) caps
  /// its OWN output at roughly `nativeLongEdge / 2` regardless of the
  /// `maxLongEdge` the caller asks for — requesting `.preview` for a
  /// target beyond that cap silently returns the half-res buffer anyway.
  /// The canvas then has to upscale that undersized buffer back up to the
  /// native extent (`EditSession.decodedForNativeCanvas`) before
  /// `prescaleForDisplay` can downscale it to the real display target: a
  /// measured, FIXED `sx == sy == 2.0` (native ÷ native/2) upscale
  /// regardless of how far beyond the cap the request went, immediately
  /// followed by a second full resample back down — both on the largest
  /// buffer in the chain, for strictly less detail than a matched-quality
  /// decode would have delivered directly.
  ///
  /// Escalating to the full-res demosaic (`.full` / `.amaze`, the same
  /// flag gate the export path already uses — `AmazeFlag`, #940) whenever
  /// the target genuinely needs more than half-res detail removes that
  /// round trip: the decode delivers (up to) exactly what the display
  /// needs, `decodedForNativeCanvas`'s own `sx ≈ 1` guard turns its
  /// upscale into a no-op, and `prescaleForDisplay` downsamples exactly
  /// once. Below the threshold `.preview` already delivers precisely the
  /// requested target (no cap ever engages), so no escalation is needed —
  /// the request is naturally "capped" at what `.preview` can serve by
  /// construction of the `<=` branch. `cappedToDelivered` above remains
  /// the downstream safety net for whatever this function's caller
  /// couldn't escalate (GPU-live / non-RAW / a decode that still
  /// undershoots for some other reason).
  ///
  /// `nativeLongEdge <= 0` (native size not yet seeded — the cold-open
  /// race) keeps `.preview`, matching the existing fallback: there is no
  /// native reference to size the escalation decision against yet.
  nonisolated public static func refineDecodeQuality(
    nativeLongEdge: CGFloat, targetLongEdge: CGFloat
  ) -> PipelineRenderer.Quality {
    guard nativeLongEdge > 0, nativeLongEdge.isFinite,
      targetLongEdge.isFinite, targetLongEdge > 0
    else { return .preview }
    guard targetLongEdge > nativeLongEdge / 2 else { return .preview }
    return AmazeFlag.isEnabled ? .amaze : .full
  }

  /// Sensor long edge (px) at/below which the GPU-live render path is used;
  /// above it the editor falls back to the CPU two-phase path (#1637 / #1647).
  ///
  /// An on-device `MemoryProbe` trace (Artemis, GPU forced on) showed a single
  /// 100 MP `test_0000.DNG` open peaks at **4.8 GB and survives** (1.3 GB
  /// headroom) — the GPU chain is only ~0.5 GB at the 1.2 MP live dims, and the
  /// M0 fit-sizing already bounds the auto-profile develop. The original gate
  /// (9000 px) was over-conservative for that case. Raised to 13000 px (≈ the
  /// 100 MP class: DJI/Hasselblad ~12288, GFX ~11648) so those bodies keep the
  /// 16 ms GPU slider; sensors beyond the validated range still fall back to
  /// CPU. #1647 M3.
  nonisolated public static let gpuLiveMaxSensorLongEdge: Int = 13000

  /// Whether the GPU-live path is allowed for a sensor of `longEdge` px.
  ///
  /// `0` (size not yet seeded) returns `false` — conservative. A
  /// bytes-provider / PhotoKit asset seeds `nativeImageSize` ASYNchronously
  /// (`seedNativeImageSizeFromMetadataAsync`), so it can still be `.zero`
  /// when the cold-open refine presents; taking the GPU path then on a
  /// possibly-huge RAW is exactly what OOM-killed a 100 MP library photo.
  /// GPU-live resumes for that asset once the size seeds and proves ≤ the
  /// threshold. URL-backed assets seed synchronously before the first
  /// render, so they are unaffected (#1637).
  nonisolated public static func gpuLiveSupportsSensor(longEdge: CGFloat) -> Bool {
    longEdge > 0 && longEdge <= CGFloat(gpuLiveMaxSensorLongEdge)
  }

  /// As-shot white balance derived from the RAW's metadata. Passed into
  /// `process(...)` so `CITemperatureAndTint`'s `neutral` reflects the
  /// camera's metered white point — the slider then behaves as a scene
  /// white-point selector (Lightroom semantics), not a delta from 6500 K.
  public struct AsShotWB: Sendable, Equatable {
    public var temperature: Double
    public var tint: Double
    public init(temperature: Double, tint: Double) {
      self.temperature = temperature
      self.tint = tint
    }
  }

  // `internal` (not `private`) so the gpu-gated `ImageEditPipeline+GpuLive`
  // extension (a sibling file) can materialise a decoded CIImage to f32 via
  // this shared Metal-backed context. Same-module access only.
  // The context is also used by the nonisolated GPU readback bridge. Its
  // synchronized lazy store preserves that access without allocating Metal
  // resources on MainActor for every Browse session.
  nonisolated let contextStorage = PipelineContext()
  package nonisolated var context: CIContext { contextStorage.value }

  /// Single-entry LRU cache around `applySceneLinearChainViaFFI`. When
  /// the user drags a post-FFI slider (sharpen* / nrColor / capture
  /// sharpening) the model hash is unchanged and the cache returns the
  /// previously computed scene-linear CIImage, skipping the ≈50 ms FFI
  /// readback. See `SceneLinearChainCache` and #661.
  nonisolated let sceneLinearChainCache = SceneLinearChainCache()

  /// Single-entry cache around the FFI readback ITSELF — the
  /// `context.render(scaled, toBitmap:...)` call inside
  /// `applySceneLinearChainViaFFI` that materialises the prescaled
  /// scene-linear CIImage into flat f32 bytes. Unlike
  /// `sceneLinearChainCache` (keyed on the model digest, so it misses on
  /// every tick of an exposure-style drag), this cache is keyed on the
  /// identity of the `decoded` CIImage + target size — both of which are
  /// invariant across a slider drag regardless of which knob moves — so
  /// it hits even when the model-keyed cache above is a guaranteed miss.
  /// See `FFIInputBufferCache` and #1959.
  nonisolated let ffiInputBufferCache = FFIInputBufferCache()

  /// Env-derived default for the fused-chain-encode kill-switch —
  /// `MAPLE_DISABLE_FUSED_CHAIN_ENCODE=1`. Read once at process start.
  /// The effective value is `fusedChainEncodeDisabled` below, which lets a
  /// test override win over this default.
  nonisolated static let fusedChainEncodeEnvDisabled: Bool =
    ProcessInfo.processInfo.environment["MAPLE_DISABLE_FUSED_CHAIN_ENCODE"] == "1"

  /// Test-only runtime override of the fused-chain-encode kill-switch.
  /// `nil` = follow the env default; non-nil forces the fused path
  /// on (`true`) or off (`false`). Process-global (the gate is a static),
  /// guarded by `fusedChainEncodeOverrideLock`. Set via
  /// `_testSetFusedChainEncodeEnabled(_:)`.
  nonisolated(unsafe) private static var fusedChainEncodeTestOverride: Bool?
  private static let fusedChainEncodeOverrideLock = NSLock()

  /// Effective fused-chain-encode disabled state — forces
  /// `processSceneLinear` / `processSceneLinearNonRaw` to always take the
  /// two-step `applySceneLinearChainViaFFI` + `encodeDisplayViaFFI`
  /// path, even when the fused-path identity gate (sharpen/nr_color both
  /// ≈0) holds. The test override (when set) wins over the env default.
  /// Mirrors `MAPLE_DISABLE_FFI_CACHE` / `MAPLE_DISABLE_FFI_INPUT_CACHE` —
  /// used by `FusedChainEncodeSliderTickPerfTests` to measure the fused
  /// ("after") vs two-step ("before") arms on the SAME build, rather than
  /// a stale git ref (#2092), and to assert the win as a machine-independent
  /// in-run ratio (#2113).
  nonisolated static var fusedChainEncodeDisabled: Bool {
    fusedChainEncodeOverrideLock.lock()
    defer { fusedChainEncodeOverrideLock.unlock() }
    if let overrideEnabled = fusedChainEncodeTestOverride { return !overrideEnabled }
    return fusedChainEncodeEnvDisabled
  }

  /// Test-only: override the `MAPLE_DISABLE_FUSED_CHAIN_ENCODE` env
  /// kill-switch at runtime. `true` forces the fused path ON, `false`
  /// forces it OFF, `nil` restores the env-derived default. The gate is
  /// process-global (a static), so this override is too — a perf bench
  /// that toggles it must invalidate the per-pipeline caches and re-warm
  /// between arms. `internal` (test target only via `@testable import`) —
  /// not part of the production surface (#2113).
  nonisolated static func _testSetFusedChainEncodeEnabled(_ enabled: Bool?) {
    fusedChainEncodeOverrideLock.lock()
    defer { fusedChainEncodeOverrideLock.unlock() }
    fusedChainEncodeTestOverride = enabled
  }

  public init() {}
}
