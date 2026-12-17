import CoreImage
import Foundation
import Metal
import os

private let logger = Logger(subsystem: "app.justmaple.aperture", category: "ImageEditPipeline")

extension ImageEditPipeline {
  // MARK: Fused chain + display encode (#2092, follow-on to #1959 / PR #2083)

  /// Fused per-tick path: `applySceneLinearChainViaFFI` followed by
  /// `encodeDisplayViaFFI` in ONE FFI call
  /// (`maple_apply_chain_and_encode_display_f32`), over ONE input buffer,
  /// producing the FINAL sRGB-gamma-encoded CIImage directly — no
  /// intermediate CIImage wrap, no second `CIContext.render` readback.
  ///
  /// Valid whenever nothing runs between the chain and the encode this
  /// tick — which, since #1043, is always. The gap used to hold
  /// `MetalKernels.applySceneSharpen` + `applySceneNRColor`, so callers had
  /// to gate on both sliders being within `1e-3` of zero, and at the
  /// reference-import defaults (`sharpenAmount: 40, nrColor: 25`, #1933)
  /// that gate essentially never held. Those kernels are gone and the Rust
  /// chain runs both stages internally, so the fused path is now reachable
  /// at any slider state. Auto runs in the encode for P3 (#4741) and
  /// whenever Richness needs the result. Ordinary sRGB uses the CI cube.
  ///
  /// Also reuses `ffiInputBufferCache` (#1959/#2083) exactly like
  /// `applySceneLinearChainViaFFI` — same key, same weak identity anchor,
  /// same #2042 bounded-target gate via `readbackCacheAnchor`.
  ///
  /// - Parameters:
  ///   - scaled: The decoded scene-linear CIImage being developed (consumed directly by the FFI via `CIContext.render`).
  ///     Rust's fused FFI chain processes these in-memory bytes and does NOT re-decode from disk.
  ///   - readbackCacheAnchor: Optional identity anchor for `ffiInputBufferCache`. Passing `nil` on unbounded (nil
  ///     `targetSize`) full-res exports skips caching to prevent pinning multi-gigabyte buffers in memory (#2042),
  ///     while `scaled` is still evaluated directly for the FFI.
  ///
  /// Deliberately does NOT consult/populate `sceneLinearChainCache` (#661):
  /// that cache stores the CHAIN-ONLY (pre-encode) CIImage, which this
  /// function never materialises. Callers must therefore check that cache
  /// FIRST and only reach this function on a miss — reusing a #661 HIT is
  /// strictly cheaper (skips the FFI entirely) than any fusion. See the
  /// call sites in `processSceneLinear` / `processSceneLinearNonRaw`.
  ///
  /// Returns `nil` on any failure (degenerate extent, render failure, FFI
  /// error) — the caller falls back to the existing two-step sequence,
  /// which has its own well-tested partial-failure fallback behaviour.
  /// This function does not attempt to replicate that fallback nuance
  /// itself (chain-stage failure vs encode-stage failure resolve to
  /// different fallback images in the two-step path); on ANY fused failure
  /// the caller simply re-derives the result via the two-step calls.
  nonisolated func applyChainAndEncodeViaFusedFFI(
    _ scaled: CIImage,
    model: AdjustmentModel,
    decodedTemperature: Double,
    decodedTint: Double,
    wbFrame: WbSliderFrame? = nil,
    whitesAnchorEv: Float = .nan,
    nrSamplingScale: Float = 1,
    nrGridOrigin: SIMD2<Int32> = .zero,
    skipAgX: Bool,
    noiseProfile: [Float]? = nil,
    iso: UInt32 = 0,
    readbackCacheAnchor: CIImage? = nil,
    targetPrimaries: CanvasColorSpace = .srgb,
    autoLattice: AutoProfileLUT.Lattice? = nil
  ) -> CIImage? {
    let extent = scaled.extent
    let w = Int(extent.width.rounded())
    let h = Int(extent.height.rounded())
    guard w > 0, h > 0 else { return nil }

    let bytesPerPixel = 16  // 4 f32 lanes
    let rowBytes = w * bytesPerPixel
    let totalBytes = rowBytes * h
    let space = CGColorSpace(name: CGColorSpace.extendedLinearITUR_2020)!

    let params = PipelineRenderer.makeParams(
      from: model,
      decodedTemperature: decodedTemperature,
      decodedTint: decodedTint,
      skipAgX: skipAgX,
      iso: iso,
      wbFrame: wbFrame, whitesAnchorEv: whitesAnchorEv, nrSamplingScale: nrSamplingScale,
      nrGridOrigin: nrGridOrigin
    )

    // Same input-readback cache check as `applySceneLinearChainViaFFI` —
    // see that function's #1959 comment for the correctness argument.
    let inputCacheKey: FFIInputBufferCache.Key? = readbackCacheAnchor.map { d in
      FFIInputBufferCache.Key(decodedID: ObjectIdentifier(d), width: w, height: h)
    }

    // Same #2042 autoreleasepool reasoning as `applySceneLinearChainViaFFI`
    // / `encodeDisplayViaFFI` — bounds the input readback buffer's
    // lifetime to this call, before the (single) output buffer here.
    return autoreleasepool {
      let inputBytes: Data
      if let inputCacheKey, let readbackCacheAnchor,
        let cachedBytes = ffiInputBufferCache.get(inputCacheKey, decoded: readbackCacheAnchor)
      {
        inputBytes = cachedBytes
      } else {
        var freshBytes = Data(count: totalBytes)
        let renderSucceeded: Bool = freshBytes.withUnsafeMutableBytes { buf -> Bool in
          guard let base = buf.baseAddress else { return false }
          context.render(
            scaled,
            toBitmap: base,
            rowBytes: rowBytes,
            bounds: CGRect(x: 0, y: 0, width: w, height: h),
            format: .RGBAf,
            colorSpace: space
          )
          return true
        }
        guard renderSucceeded else {
          logger.error("applyChainAndEncodeViaFusedFFI: CIContext.render failed; falling through")
          return nil
        }
        if let inputCacheKey, let readbackCacheAnchor {
          ffiInputBufferCache.put(inputCacheKey, freshBytes, decoded: readbackCacheAnchor)
        }
        inputBytes = freshBytes
      }

      let outputBytes: Data
      do {
        outputBytes = try mapleStage("fused chain+encode") {
          if let autoLattice {
            return try PipelineRenderer.applyChainAndEncodeDisplayAuto(
              inputBytes: inputBytes, width: w, height: h, params: params,
              curves: PipelineRenderer.ChainToneCurves(model: model),
              noiseProfile: noiseProfile, localAdjustments: model.localAdjustments,
              target: targetPrimaries, lattice: autoLattice)
          }
          return try PipelineRenderer.applyChainAndEncodeDisplayTarget(
            inputBytes: inputBytes, width: w, height: h, params: params,
            targetPrimaries: targetPrimaries.wireValue,
            // #4738: point / display / parametric curves ride alongside the
            // scalar params; the live canvas already showed them.
            curves: PipelineRenderer.ChainToneCurves(model: model),
            noiseProfile: noiseProfile,
            // #3338: the mask stack has to ride every render call — raw-core
            // applies it inside the scene-linear chain.
            localAdjustments: model.localAdjustments
          )
        }
      } catch {
        logger.error(
          "applyChainAndEncodeViaFusedFFI: FFI error: \(error.localizedDescription, privacy: .public)"
        )
        return nil
      }
      // #4738: raw-core's `render` warps perspective in `finish` (after
      // develop, before crop) and the GPU-live present warps per tick; the
      // FFI chain path never did, so refine and export lost the correction.
      let warpedBytes: Data
      do {
        warpedBytes = try mapleStage("perspective") {
          try PipelineRenderer.applyPerspective(
            bytes: outputBytes, width: w, height: h, perspective: model.perspective)
        }
      } catch {
        logger.error(
          "applyChainAndEncodeViaFusedFFI: perspective error: \(error.localizedDescription, privacy: .public)"
        )
        return nil
      }

      // Output is gamma-encoded in `targetPrimaries`' primaries — tag
      // the CIImage to MATCH (#3190), same rule as
      // `encodeDisplayViaFFI`'s successful result.
      let tag =
        targetPrimaries == .displayP3
        ? Self.displayEncodedColorSpaceP3 : Self.displayEncodedColorSpace
      return mapleStage("fused chain+encode CIImage build") {
        CIImage(
          bitmapData: warpedBytes,
          bytesPerRow: rowBytes,
          size: CGSize(width: w, height: h),
          format: .RGBAf,
          colorSpace: tag
        )
      }
    }
  }

  // MARK: Display encode (Rec.2020 → sRGB Oklab gamut compression) — #877

  /// Color space the gamut-correct display encode (`encodeDisplayViaFFI`)
  /// hands back: **sRGB-gamma-encoded sRGB-primary**. CoreImage reads this
  /// tag and converts sRGB → the canvas output (P3) WITHOUT a Rec.2020→sRGB
  /// per-channel clamp — that clamp is exactly the #871/#877 wide-gamut-green
  /// blowout, and `encodeDisplayViaFFI` has already replaced it with
  /// raw-core's hue-preserving Oklab compression.
  nonisolated public static let displayEncodedColorSpace =
    CGColorSpace(name: CGColorSpace.sRGB)!

  /// Display P3 counterpart of `displayEncodedColorSpace` (#3190) — the
  /// tag for a buffer `encodeDisplayViaFFI` encoded at
  /// `CanvasColorSpace.displayP3`. Using this (not the sRGB tag above) on
  /// a P3-gamma-encoded buffer is what makes the P3 canvas toggle
  /// actually change the rendered bytes' color management instead of
  /// silently re-tagging a still-sRGB buffer.
  nonisolated public static let displayEncodedColorSpaceP3 =
    CGColorSpace(name: CGColorSpace.displayP3)!

  /// Apply raw-core's canonical display encode (#877, P3-aware since
  /// #3190) to a post-AgX **display-linear Rec.2020** CIImage: materialise
  /// it to f32 RGBA, hand it to the `maple_encode_display_richness_f32` FFI (Oklab
  /// gamut compression against `targetPrimaries`' hull + display gamma —
  /// the EXACT stages the CPU/CLI reference runs between AgX and the Auto
  /// Profile cube), and wrap the result back into a CIImage tagged to
  /// match `targetPrimaries`.
  ///
  /// This makes the Apple canvas gamut-correct for wide-gamut content by
  /// construction: it shares raw-core's reference math instead of relying on
  /// CoreImage's implicit per-channel-clamp Rec.2020→sRGB conversion at the
  /// `createCGImage` boundary. It runs for BOTH `Profile::Neutral` (gamut-
  /// correct base) and `Profile::Auto` (the cube then applies on the matching
  /// sRGB-encoded domain).
  ///
  /// Returns `nil` on any failure (degenerate extent, `CIContext.render`
  /// failure, or FFI error). A `nil` result is **load-bearing**: the encode
  /// and the sRGB-tagged Auto cube must travel together. The caller MUST NOT
  /// apply the sRGB cube to the un-encoded (still Rec.2020-tagged) input on
  /// failure — that color-space mismatch is exactly the #871/#877 wide-gamut
  /// blowout on the error path. On `nil`, the caller falls back to the plain
  /// Rec.2020 buffer with NO cube (behaving like `Profile::Neutral`), so
  /// CoreImage's own Rec.2020→canvas conversion runs coherently. See
  /// `applyAutoCubeIfEncoded`.
  ///
  /// `targetPrimaries` (#3190, default `.srgb` — every pre-existing call
  /// site keeps its old behavior unchanged) selects which primaries' hull
  /// the Oklab gamut compression targets AND which colorspace the result
  /// is tagged: `CanvasImageView` (the GPU-live loading-gap backdrop /
  /// the CPU-only fallback path) honors `CanvasColorSpace.current` this
  /// way instead of always encoding sRGB regardless of the user's canvas
  /// setting.
  nonisolated func encodeDisplayViaFFI(
    _ input: CIImage,
    targetPrimaries: CanvasColorSpace = .srgb,
    richness: Float,
    autoLattice: AutoProfileLUT.Lattice? = nil
  ) -> CIImage? {
    let extent = input.extent
    let w = Int(extent.width.rounded())
    let h = Int(extent.height.rounded())
    guard w > 0, h > 0 else {
      logger.error("encodeDisplayViaFFI: degenerate extent \(w)x\(h); no encode")
      return nil
    }

    let bytesPerPixel = 16  // 4 f32 lanes
    let rowBytes = w * bytesPerPixel
    let totalBytes = rowBytes * h
    // Materialise the post-AgX display-linear Rec.2020 buffer.
    let rec2020 = CGColorSpace(name: CGColorSpace.extendedLinearITUR_2020)!

    // #2042 — same round-trip shape (and same ~GB-scale overlap risk)
    // as `applySceneLinearChainViaFFI` above: `inputBytes` (the
    // rendered `input` CIImage) and `outputBytes` (the FFI result)
    // are both ~totalBytes. By the time THIS function is entered, the
    // scene-linear chain's own round trip has already returned (its
    // autoreleasepool already drained), so its buffers are gone —
    // this pool's job is to make sure THIS stage's `inputBytes` (plus
    // any autoreleased CoreImage/Foundation scratch) doesn't linger
    // into whatever the caller does next (`MapleExporter`'s encode,
    // or the live-canvas publish).
    return autoreleasepool {
      var inputBytes = Data(count: totalBytes)
      let renderSucceeded: Bool = inputBytes.withUnsafeMutableBytes { buf -> Bool in
        guard let base = buf.baseAddress else { return false }
        context.render(
          input,
          toBitmap: base,
          rowBytes: rowBytes,
          bounds: CGRect(x: 0, y: 0, width: w, height: h),
          format: .RGBAf,
          colorSpace: rec2020
        )
        return true
      }
      guard renderSucceeded else {
        logger.error("encodeDisplayViaFFI: CIContext.render failed; no encode")
        return nil
      }

      let outputBytes: Data
      do {
        outputBytes = try mapleStage("encode display (Oklab gamut)") {
          if let autoLattice {
            return try PipelineRenderer.encodeDisplayAuto(
              inputBytes: inputBytes, width: w, height: h, target: targetPrimaries,
              lattice: autoLattice, richness: richness)
          }
          return try PipelineRenderer.encodeDisplay(
            inputBytes: inputBytes, width: w, height: h,
            targetPrimaries: targetPrimaries.wireValue, richness: richness
          )
        }
      } catch {
        logger.error(
          "encodeDisplayViaFFI: FFI error: \(error.localizedDescription, privacy: .public)")
        return nil
      }
      // `inputBytes` dies at this closure's scope exit (the
      // autoreleasepool boundary), not merely "whenever ARC gets
      // around to it" — see the comment on the sibling round trip.

      // The bytes are now gamma-encoded in `targetPrimaries`' primaries
      // — tag the CIImage to MATCH (#3190: sRGB tag for a still-sRGB
      // buffer, P3 tag for a P3-encoded one) so CoreImage does no
      // further gamut clamp/re-interpretation.
      let tag =
        targetPrimaries == .displayP3
        ? Self.displayEncodedColorSpaceP3 : Self.displayEncodedColorSpace
      return mapleStage("display CIImage build") {
        CIImage(
          bitmapData: outputBytes,
          bytesPerRow: rowBytes,
          size: CGSize(width: w, height: h),
          format: .RGBAf,
          colorSpace: tag
        )
      }
    }
  }

  /// Resolve the final display image, enforcing the **encode + cube travel
  /// together** invariant (#877 error-path fix).
  ///
  /// `encoded` is the result of `encodeDisplayViaFFI`: a non-nil
  /// display-encoded CIImage on success, or `nil` when the gamut-correct
  /// encode failed. `profileLUT` is non-nil only when `DisplayEncodePlan`
  /// kept the external cube. In-core Auto passes through unchanged.
  /// `fallback` is the un-encoded, **Rec.2020-tagged** display-linear image.
  ///
  /// On success the sRGB-tagged Auto cube applies on its matching
  /// sRGB-encoded domain. On encode failure we return the Rec.2020 `fallback`
  /// **without** the cube — applying the sRGB cube to a Rec.2020 buffer is a
  /// color-space mismatch that reintroduces the #871/#877 wide-gamut blowout.
  /// Dropping to the cube-less Rec.2020 buffer mirrors `Profile::Neutral` and
  /// lets CoreImage do its own coherent Rec.2020→canvas conversion.
  ///
  /// Pure (no `self`/actor state) so the invariant is unit-testable without
  /// forcing an FFI failure — see `AutoProfileCanvasParityTests`.
  nonisolated static func applyAutoCubeIfEncoded(
    encoded: CIImage?,
    fallback: CIImage,
    profileLUT: CIFilter?
  ) -> CIImage {
    guard let encoded else {
      // Encode failed: NO cube on the Rec.2020 buffer (Neutral fallback).
      return fallback
    }
    return AutoProfileLUT.apply(profileLUT, to: encoded)
  }
}
