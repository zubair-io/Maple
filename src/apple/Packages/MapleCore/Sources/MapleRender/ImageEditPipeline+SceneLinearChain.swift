import CoreImage
import Foundation
import Metal
import os

private let logger = Logger(subsystem: "app.justmaple.aperture", category: "ImageEditPipeline")

extension ImageEditPipeline {
  // MARK: FFI per-tick chain helper

  /// Render `scaled` to a fp16 RGBA byte buffer via the pipeline's
  /// CIContext, hand it to the Rust `apply_scene_linear_chain` FFI to
  /// run the cheap-stages chain (WB → tone → vibrance → saturation →
  /// clarity → texture → dehaze → nr_luminance → optional AgX), then
  /// wrap the FFI's output back into a CIImage at the same extent.
  ///
  /// This collapses 8 Metal-kernel CIImage compositions into one
  /// flat-buffer round-trip plus a single CIImage wrap. The CIContext
  /// render is a Metal-backed render so the input materialisation
  /// stays on the GPU until the byte copy.
  ///
  /// `decodedTemperature` / `decodedTint` are the WB the cached buffer
  /// was decoded at by the Rust FFI (sidecar Temperature/Tint when an
  /// XMP was applied; 6500/0 otherwise). The chain runs the WB delta
  /// `wb_gains(live) / wb_gains(decoded)` so opening a saved sidecar
  /// doesn't double-apply WB. `skipAgX` flips off the AgX tail for
  /// non-RAW input that already has a tone curve baked in.
  ///
  /// `decodedSource` (#1959) is the UN-prescaled decoded CIImage `scaled`
  /// was derived from (`Self.prescaleForDisplay(decoded, targetSize:)` in
  /// the caller) — it is used ONLY as an identity anchor for
  /// `ffiInputBufferCache`'s key, never rendered directly. The prescale is
  /// a pure function of `(decoded, targetSize)`, so the SAME `decoded`
  /// instance at the SAME target dims always reads back to the SAME
  /// bytes; passing it lets a cache hit skip the GPU→CPU readback below
  /// entirely even when `sceneLinearChainCache` above is a guaranteed miss
  /// (e.g. every tick of an exposure-style drag, where the model digest
  /// changes by design). `nil` (the default) disables the input cache
  /// for that call. CONSTRAINT (#2042): callers must pass `nil` for
  /// UNBOUNDED (nil-`targetSize`, full-resolution) renders — export and
  /// full-res preview paths — because a `put` there would pin a
  /// full-resolution f32 buffer (~1.6 GB at 100 MP) in the single slot
  /// until the next put, defeating the export-memory bounding. Slider
  /// drag ticks always carry a viewport target, so gating on a non-nil
  /// `targetSize` costs the drag path nothing.
  nonisolated func applySceneLinearChainViaFFI(
    _ scaled: CIImage,
    model: AdjustmentModel,
    decodedTemperature: Double,
    decodedTint: Double,
    wbFrame: WbSliderFrame? = nil,
    whitesAnchorEv: Float = .nan,
    nrSamplingScale: Float = 1,
    nrGridOrigin: SIMD2<Int32> = .zero,
    skipAgX: Bool,
    assetID: UUID? = nil,
    noiseProfile: [Float]? = nil,
    iso: UInt32 = 0,
    decodedSource: CIImage? = nil
  ) -> CIImage {
    let extent = scaled.extent
    let w = Int(extent.width.rounded())
    let h = Int(extent.height.rounded())
    guard w > 0, h > 0 else { return scaled }

    // #661 — cache check. When the caller provides an `assetID` and
    // every scene-linear input matches the previously rendered tick,
    // return the cached CIImage and skip the FFI round-trip entirely.
    // The post-FFI Metal kernels (sharpen + nr_color) still run on
    // top — that's by design: they're the sliders the cache is
    // supposed to make cheap. See `SceneLinearChainCache` for the
    // key shape and correctness invariants.
    let cacheKey: SceneLinearChainCache.Key? = assetID.map { id in
      SceneLinearChainCache.make(
        assetID: id,
        model: model,
        decodedTemperature: decodedTemperature,
        decodedTint: decodedTint,
        skipAgX: skipAgX,
        width: w,
        height: h,
        wbFrame: wbFrame, whitesAnchorEv: whitesAnchorEv, nrSamplingScale: nrSamplingScale,
        nrGridOrigin: nrGridOrigin
      )
    }
    if let cacheKey, let hit = sceneLinearChainCache.get(cacheKey) {
      return hit
    }

    let bytesPerPixel = 16  // 4 f32 lanes (#487 — migrated from fp16 / 8 B/px)
    let rowBytes = w * bytesPerPixel
    let totalBytes = rowBytes * h
    let space = CGColorSpace(name: CGColorSpace.extendedLinearITUR_2020)!

    // Run the FFI chain. On error, log and fall through to the
    // unprocessed input — the Apple side still shows pixels rather
    // than going black on a kernel hiccup.
    let params = PipelineRenderer.makeParams(
      from: model,
      decodedTemperature: decodedTemperature,
      decodedTint: decodedTint,
      skipAgX: skipAgX,
      iso: iso,
      wbFrame: wbFrame, whitesAnchorEv: whitesAnchorEv, nrSamplingScale: nrSamplingScale,
      nrGridOrigin: nrGridOrigin
    )

    // #1959 — input-readback cache check. `scaled` is a pure function
    // of `(decodedSource, w, h)` (see `Self.prescaleForDisplay`), so
    // the flat f32 bytes a fresh `context.render(scaled, ...)` would
    // produce are identical to whatever the last call at this same
    // (decodedSource, w, h) already read back — regardless of how the
    // model changed in between. The `get`/`put` calls below also pass
    // the live `decodedSource` instance: the cache's weak identity
    // anchor requires `===` on it, so an `ObjectIdentifier` recycled
    // by a later allocation can never serve a previous image's bytes.
    // See `FFIInputBufferCache` for the key shape and correctness
    // invariant.
    let inputCacheKey: FFIInputBufferCache.Key? = decodedSource.map { d in
      FFIInputBufferCache.Key(decodedID: ObjectIdentifier(d), width: w, height: h)
    }

    // #2042 — the round trip below allocates an ~totalBytes `inputBytes`
    // buffer (the rendered `scaled` CIImage) AND an ~totalBytes
    // `outputBytes` buffer (the FFI result) — at 100 MP that's ~1.6 GB
    // each, ~3.2 GB live together for the FFI call. `autoreleasepool`
    // guarantees `inputBytes` plus any Foundation/CoreImage temporaries
    // autoreleased while rendering it (CoreImage's `context.render`
    // implementation is not under our control and is known to
    // autorelease scratch buffers) are released the instant this
    // function returns — BEFORE the next stage (the sibling
    // `encodeDisplayViaFFI` round trip) allocates its own
    // ~GB-scale buffers. Without
    // this, Swift gives no guarantee `inputBytes` is freed before
    // function return (ARC's last-use release is an optimisation, not
    // a promise, and autoreleased temporaries only die at a pool
    // drain) — so per-stage buffers can stack instead of superseding
    // one another across a single render. A cache HIT below skips the
    // render (and its autoreleased scratch) entirely, but the pool
    // still bounds the FFI output buffer's lifetime the same way.
    let wrapped: CIImage? = autoreleasepool {
      // Materialise scaled CIImage -> f32 RGBA bytes, or reuse the
      // bytes from the last tick's readback when the input cache
      // holds a hit for (decodedSource, w, h) — #1959.
      let inputBytes: Data
      if let inputCacheKey, let decodedSource,
        let cachedBytes = ffiInputBufferCache.get(inputCacheKey, decoded: decodedSource)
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
          logger.error("applySceneLinearChainViaFFI: CIContext.render failed; falling through")
          return nil
        }
        if let inputCacheKey, let decodedSource {
          ffiInputBufferCache.put(inputCacheKey, freshBytes, decoded: decodedSource)
        }
        inputBytes = freshBytes
      }

      let outputBytes: Data
      do {
        outputBytes = try mapleStage("apply scene-linear chain") {
          try PipelineRenderer.applySceneLinearChain(
            inputBytes: inputBytes, width: w, height: h, params: params,
            noiseProfile: noiseProfile,
            // #3338: the mask stack has to ride every render call — raw-core
            // applies it inside the scene-linear chain.
            localAdjustments: model.localAdjustments
          )
        }
      } catch {
        logger.error(
          "applySceneLinearChainViaFFI: FFI error: \(error.localizedDescription, privacy: .public)")
        return nil
      }
      // `inputBytes` has no further use after this point — falling
      // out of this closure's scope (the autoreleasepool boundary)
      // is what actually drops it, rather than relying on it to
      // happen to be optimised away before function return.

      // Wrap the FFI output back into a CIImage. The bytes are f32
      // RGBA in extendedLinearITUR_2020 — same colour space the FFI
      // input was in, so the downstream display encode sees the
      // buffer it expects.
      return mapleStage("FFI chain CIImage build") {
        CIImage(
          bitmapData: outputBytes,
          bytesPerRow: rowBytes,
          size: CGSize(width: w, height: h),
          format: .RGBAf,
          colorSpace: space
        )
      }
    }
    guard let wrapped else {
      // Either the render or the FFI call failed above (already
      // logged inside the pool) — fall through to the unprocessed
      // input, matching the pre-#2042 control flow exactly.
      return scaled
    }
    // #661 — store only on the success path. The failure branch above
    // must not pollute the cache or a recovered pipeline would
    // silently return the unprocessed input on the next tick.
    if let cacheKey {
      sceneLinearChainCache.put(cacheKey, wrapped)
    }
    return wrapped
  }
}
