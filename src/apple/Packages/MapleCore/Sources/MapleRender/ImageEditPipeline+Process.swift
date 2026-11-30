import CoreImage
import Foundation
import Metal
import os

private let logger = Logger(subsystem: "app.justmaple.aperture", category: "ImageEditPipeline")

extension ImageEditPipeline {
  // MARK: Process (non-RAW path — skip WB calibration)

  /// Scene-linear chain for non-RAW input. Identical to
  /// `processSceneLinear` except the WhiteBalance kernel is bypassed by
  /// default — non-RAW images already had source-light WB baked in by
  /// the camera or original editor, so the slider semantics shift from
  /// "correct the source illuminant" (RAW) to "creative warmth/cool
  /// shift on top of whatever the JPEG was baked at" (non-RAW).
  ///
  /// The simplest behaviour ships here: when `model.temperature == 6500`
  /// and `model.tint == 0` (the non-RAW default), the WB kernel is
  /// short-circuited via `decodedAtModel == .default`. Off-default
  /// values apply a multiplicative D65→target shift through the same
  /// kernel, mirroring how Lightroom treats the WB sliders on a JPEG.
  nonisolated public func processSceneLinearNonRaw(
    decoded: CIImage,
    model: AdjustmentModel,
    targetSize: CGSize? = nil,
    assetID: UUID? = nil,
    // Same #3190 review follow-up as `processSceneLinear`'s parameter of
    // the same name: a caller compositing a film-look cube (sRGB-baked)
    // on this function's output must pass `.srgb` here whenever its
    // lattice is active, so the encode doesn't hand it P3-encoded bytes.
    targetPrimariesOverride: CanvasColorSpace? = nil
  ) -> CIImage {
    let scaled = Self.prescaleForDisplay(decoded, targetSize: targetSize)

    // Non-RAW WB: identity at user's "as shot" (6500/0). The FFI
    // applies the live-vs-decoded delta the same way the retired
    // WhiteBalance.metal kernel did — pass `(6500, 0)` as the
    // decoded baseline so the chain treats the user's slider value
    // as the absolute target and short-circuits at the default.
    //
    // `skipAgX: true` because non-RAW input is ALREADY display-encoded
    // content (sRGB JPEG, HEIF photo, PNG screenshot). The bytes were
    // tone-mapped at capture by the camera or the renderer that
    // produced them; AgX is a scene-referred view transform expecting
    // extended dynamic range, so applying it to display-bound input
    // double-tone-maps (white at 1.0 compresses to ~0.82, screenshots
    // come back dim and warm). Reference renderers / Lightroom skip their default
    // tone curve on non-RAW for the same reason.
    //
    // The contrast slider (which AgX normally consumes via curve
    // slope modulation) is therefore unused on the non-RAW path; for
    // default sliders today, output is near-passthrough.
    // #2092 — fused chain+encode fast path. Nothing runs between the
    // chain and the encode any more (#1043 retired the intervening
    // Metal sharpen / nr_color kernels), so the only remaining gate is
    // that the #661 `sceneLinearChainCache` would MISS anyway (a HIT
    // there is strictly cheaper: it skips the FFI entirely).
    if !Self.fusedChainEncodeDisabled {
      let extent = scaled.extent
      let w = Int(extent.width.rounded())
      let h = Int(extent.height.rounded())
      if w > 0, h > 0 {
        let wouldMissChainCache: Bool = {
          guard let assetID else { return true }
          let key = SceneLinearChainCache.make(
            assetID: assetID, model: model,
            decodedTemperature: 6500.0, decodedTint: 0.0,
            skipAgX: true, width: w, height: h, wbFrame: nil
          )
          return sceneLinearChainCache.get(key) == nil
        }()
        if wouldMissChainCache,
          let fusedEncoded = applyChainAndEncodeViaFusedFFI(
            scaled, model: model,
            decodedTemperature: 6500.0, decodedTint: 0.0,
            skipAgX: true,
            readbackCacheAnchor: targetSize != nil ? decoded : nil,
            // No Auto Profile cube on the non-RAW path, so this
            // is always safe to honor the canvas setting directly
            // (#3190) UNLESS the caller is about to composite an
            // sRGB-baked film-look cube (`targetPrimariesOverride`,
            // review follow-up).
            targetPrimaries: targetPrimariesOverride ?? CanvasColorSpace.current
          )
        {
          return fusedEncoded
        }
      }
    }

    // #1959/#2042 — the input-readback cache is gated to BOUNDED
    // (non-nil `targetSize`) renders: slider drag ticks always carry a
    // viewport target, while the full-res paths (`renderForExport`,
    // `RenderActor.renderPreview`) pass `targetSize: nil` and would
    // otherwise `put` a full-resolution f32 buffer (~1.6 GB at 100 MP)
    // into the single slot, retained until the next put — directly
    // against the #2042 export-memory bounding. Passing `nil` here
    // skips both the cache lookup AND the populate.
    let chained = applySceneLinearChainViaFFI(
      scaled, model: model,
      decodedTemperature: 6500.0, decodedTint: 0.0,
      skipAgX: true,
      assetID: assetID,
      decodedSource: targetSize != nil ? decoded : nil
    )

    // Sharpen + nr_color now run INSIDE `chained` — the per-tick Rust
    // chain applies them at their canonical scene-linear positions
    // (#1043 retired the post-AgX Metal kernels that used to sit here).
    // Display encode (#877, P3-aware since #3190) — same gamut-correct
    // Oklab compression + gamma the RAW path uses, replacing CoreImage's
    // implicit per-channel clamp at the canvas boundary. Non-RAW input is
    // already sRGB-gamut content promoted into the Rec.2020 working
    // space, so this is the matching encode and keeps the non-RAW canvas
    // consistent with the RAW canvas (both honor the same
    // `CanvasColorSpace.current` target and tag the result to match). On
    // encode failure fall back to the Rec.2020 buffer (no cube on this
    // path) — CoreImage then does its own coherent Rec.2020→canvas
    // conversion.
    return encodeDisplayViaFFI(
      chained, targetPrimaries: targetPrimariesOverride ?? CanvasColorSpace.current
    ) ?? chained
  }

  // MARK: Process (scene-linear path — Plan 1 FFI split)

  /// Apply the Plan-1 minimal display-domain chain to a scene-linear
  /// CIImage decoded by `decodeSceneLinear`:
  ///
  ///   1. Lanczos prescale (now numerically meaningful — input is
  ///      scene-linear Rec.2020 fp16, not display-encoded sRGB u8).
  ///   2. AgX Metal kernel — exactly one display-domain op. The
  ///      `applyAgXViewTransform` wrapper hard-fails (DEBUG) / logs
  ///      `os_log` `.error` (Release) on kernel-load failure rather
  ///      than silently returning the untransformed scene-linear
  ///      image (see Task 4 Step 4.0a).
  ///
  /// The Rec.2020->sRGB encode happens at the `CIContext.createCGImage`
  /// call site in the live canvas view (originally `FullImageView`'s
  /// `CIImageView`, now `CanvasImageView`; forced to sRGB output by Task 4
  /// Step 4.0b). The encode is therefore exactly once, outside the
  /// development chain, and deterministic.
  ///
  /// `model` is reserved for future plans (Plan 2 ports the development
  /// chain). In Plan 1 only `model.contrast` is consumed (it modulates
  /// the AgX sigmoid slope).
  ///
  /// `asShot` is unused in Plan 1; reserved for the WB Metal kernel
  /// in Plan 2.
  ///
  /// `decodedAtModel` is unused.
  /// `wbFrame` (#5377): the capture decode's slider frame and creative
  /// stage. The decoded buffer is a capture result, so the chain runs the
  /// creative stage at the model's absolute slider pair — the same stage a
  /// fresh develop runs — and `asShot` no longer anchors anything.
  nonisolated public func processSceneLinear(
    decoded: CIImage,
    model: AdjustmentModel,
    targetSize: CGSize? = nil,
    asShot: AsShotWB? = nil,
    decodedAtModel: AdjustmentModel? = nil,
    profileLUT: CIFilter? = nil,
    assetID: UUID? = nil,
    noiseProfile: [Float]? = nil,
    iso: UInt32 = 0,
    wbFrame: WbSliderFrame? = nil,
    whitesAnchorEv: Float = .nan,
    nrSamplingScale: Float = 1,
    nrGridOrigin: SIMD2<Int32> = .zero,
    // #3190 review follow-up: `FilmLookCube.apply` (baked/fit in sRGB,
    // same as the Auto Profile cube) runs on THIS function's output at
    // every call site that has a film look active. Export passes its
    // format's primaries; when nil, the encode follows the canvas
    // (`DisplayEncodePlan.resolve`). A caller that is about to composite
    // a film-look cube on the result MUST pass `.srgb` here whenever its
    // lattice is active, which also keeps an Auto render on the sRGB
    // encode + cube route.
    targetPrimariesOverride: CanvasColorSpace? = nil
  ) -> CIImage {
    let scaled = Self.prescaleForDisplay(decoded, targetSize: targetSize)
    let renderNrSamplingScale = NoiseSamplingScale.reduced(
      nrSamplingScale, from: decoded.extent.size, to: scaled.extent.size)

    // FFI-collapse path: white_balance → scene_tone_controls →
    // vibrance → saturation → clarity → texture → dehaze →
    // nr_luminance → AgX all run in a single FFI call against the
    // canonical Rust core. Replaces 9 separate Metal-kernel CIImage
    // compositions with one round-trip — and inherits the Rust
    // pipeline's algorithmic decisions verbatim, which closes the
    // drift between Apple and Rust on every cheap stage.
    //
    // White balance (#5377): the decode is a capture result, which no
    // white balance has touched, and the chain's creative stage renders it
    // at the model's slider pair. For a RAW, `asShot` only feeds the log
    // and the chain cache key.
    let _ = decodedAtModel
    let frame = wbFrame
    // #4741: on a P3 target the Auto tail runs inside the encode, so the
    // wide gamut survives; an sRGB target keeps the encode + cube route.
    let encodePlan = DisplayEncodePlan.resolve(
      requested: targetPrimariesOverride ?? CanvasColorSpace.current, profileLUT: profileLUT)
    let decodedTemp = asShot?.temperature ?? 6500.0
    let decodedTint = asShot?.tint ?? 0.0
    if let asShot {
      logger.notice(
        "processSceneLinear asShot=\(asShot.temperature, format: .fixed(precision: 0))K/\(asShot.tint, format: .fixed(precision: 1)) live=\(model.temperature, format: .fixed(precision: 0))K/\(model.tint, format: .fixed(precision: 1)) → decodedTemp=\(decodedTemp, format: .fixed(precision: 0))"
      )
    } else {
      logger.notice(
        "processSceneLinear asShot=NIL live=\(model.temperature, format: .fixed(precision: 0))K/\(model.tint, format: .fixed(precision: 1)) → decodedTemp=\(decodedTemp, format: .fixed(precision: 0))"
      )
    }

    // #2092 — fused chain+encode fast path. Nothing runs between the
    // chain and the encode any more (#1043 retired the intervening
    // Metal sharpen / nr_color kernels), so the only remaining gate is
    // that the #661 `sceneLinearChainCache` would MISS anyway (a HIT
    // there is strictly cheaper: it skips the FFI entirely). Bounded to
    // On success, the Auto Profile cube (if any) is the ONLY remaining step
    // — it applies AFTER the encode either way, fused or not, so
    // applying it here to `fusedEncoded` matches
    // `applyAutoCubeIfEncoded`'s success branch exactly.
    if !Self.fusedChainEncodeDisabled {
      let extent = scaled.extent
      let w = Int(extent.width.rounded())
      let h = Int(extent.height.rounded())
      if w > 0, h > 0 {
        let wouldMissChainCache: Bool = {
          guard let assetID else { return true }
          let key = SceneLinearChainCache.make(
            assetID: assetID, model: model,
            decodedTemperature: decodedTemp, decodedTint: decodedTint,
            skipAgX: false, width: w, height: h, wbFrame: frame, whitesAnchorEv: whitesAnchorEv,
            nrSamplingScale: renderNrSamplingScale, nrGridOrigin: nrGridOrigin
          )
          return sceneLinearChainCache.get(key) == nil
        }()
        if wouldMissChainCache,
          let fusedEncoded = applyChainAndEncodeViaFusedFFI(
            scaled, model: model,
            decodedTemperature: decodedTemp, decodedTint: decodedTint,
            wbFrame: frame, whitesAnchorEv: whitesAnchorEv, nrSamplingScale: renderNrSamplingScale,
            nrGridOrigin: nrGridOrigin,
            skipAgX: false,
            noiseProfile: noiseProfile,
            iso: iso,
            readbackCacheAnchor: targetSize != nil ? decoded : nil,
            // #3190: the Auto cube is fit in sRGB, so it only ever
            // follows an sRGB encode; on P3 the tail runs inside the
            // encode instead (#4741).
            targetPrimaries: encodePlan.target,
            p3Auto: encodePlan.p3Auto
          )
        {
          return AutoProfileLUT.apply(encodePlan.cube, to: fusedEncoded)
        }
      }
    }

    // #1959/#2042 — the input-readback cache is gated to BOUNDED
    // (non-nil `targetSize`) renders: slider drag ticks always carry a
    // viewport target, while the full-res paths (`renderForExport`,
    // `RenderActor.renderPreview`) pass `targetSize: nil` and would
    // otherwise `put` a full-resolution f32 buffer (~1.6 GB at 100 MP)
    // into the single slot, retained until the next put — directly
    // against the #2042 export-memory bounding. Passing `nil` here
    // skips both the cache lookup AND the populate.
    let chained = applySceneLinearChainViaFFI(
      scaled, model: model,
      decodedTemperature: decodedTemp, decodedTint: decodedTint,
      wbFrame: frame, whitesAnchorEv: whitesAnchorEv, nrSamplingScale: renderNrSamplingScale,
      nrGridOrigin: nrGridOrigin,
      skipAgX: false,
      assetID: assetID,
      noiseProfile: noiseProfile,
      iso: iso,
      decodedSource: targetSize != nil ? decoded : nil
    )

    // sharpen + nr_color are INSIDE `chained` (#1043). They used to run
    // here as post-AgX Metal kernels, i.e. in display-linear Rec.2020
    // rather than the scene-linear domain the reference (Rust CPU)
    // pipeline runs them in — a deliberate domain change bought to keep
    // sharpen (~33 ms / 2 MP on CPU) off the slider tick. With the
    // wgpu/WGSL chain shipping as the default GPU path, that trade is
    // no longer worth its cost: the Metal kernels were the last copy of
    // render math outside Rust + WGSL, and the domain shift was
    // exercised on nearly every image (the reference-import defaults are
    // sharpenAmount = 40 and nrColor = 25). Both stages now run once, in
    // the Rust chain, at develop's canonical scene-linear position — the
    // same position the GPU chain uses — so this CPU path is once again
    // a faithful oracle for it. The tick-budget cost lands only on the
    // fallback; the GPU path is the one held to 16 ms.
    // Display encode (#877) — the EXACT raw-core view-encode the CPU/CLI
    // reference runs between AgX and the Auto Profile cube:
    // `rec2020_to_display` (hue-preserving Oklab gamut compression, #438 /
    // P3-aware since #3190) + `srgb_gamma_encode`. Runs for BOTH profiles.
    // This replaces the implicit, per-channel-CLAMPED Rec.2020→sRGB
    // conversion CoreImage used to do at the `createCGImage` boundary —
    // that clamp drove saturated wide-gamut greens up / blue to zero and
    // diverged from the reference (#871's `_MG_3620` blowout). After this
    // op the buffer is gamma-encoded [0,1] in `targetPrimaries`, tagged
    // to match, so:
    //   * Neutral is gamut-correct (no green clip), matching the CLI, and
    //     honors `CanvasColorSpace.current` (P3 target when selected).
    //   * Auto on an sRGB target: the cube below applies on its matching
    //     sRGB-encoded domain (it is fit in sRGB). Auto on a P3 target:
    //     the tail runs inside the encode and no cube follows (#4741). A
    //     caller compositing a film-look cube afterward (also sRGB-baked)
    //     pins the sRGB route via `targetPrimariesOverride`.
    //   * the canvas raster (`createCGImage(displayP3)`) converts
    //     the tagged buffer → P3 with all values in-gamut — nothing
    //     clips, whether the buffer was already P3 (a no-op convert) or
    //     still sRGB.
    let encoded = encodeDisplayViaFFI(
      chained, targetPrimaries: encodePlan.target, p3Auto: encodePlan.p3Auto)
    // Auto Profile (#812) — the LAST display-space op, matching the CPU
    // path's `auto_profile` → quantize order. `profileLUT` is a
    // CIColorCubeWithColorSpace tagged sRGB; on a successful encode its
    // input is already in that exact space, so CoreImage's cube color
    // management is a no-op convert. Nil for `Profile::Neutral` — the
    // canvas then renders the gamut-correct AgX+encode output. The caller
    // resolves + caches the cube per image via `AutoProfileLUT` so this is
    // never a per-tick cost.
    //
    // #877 error-path safety: the sRGB cube and the sRGB encode travel
    // together. If the encode FAILED (`encoded == nil`), applying the
    // sRGB-tagged cube to the un-encoded Rec.2020 buffer would be a
    // color-space mismatch that reintroduces the wide-gamut blowout —
    // `applyAutoCubeIfEncoded` drops to the cube-less Rec.2020 fallback
    // (Neutral) instead.
    return Self.applyAutoCubeIfEncoded(
      encoded: encoded, fallback: chained, profileLUT: encodePlan.cube
    )
  }
}
