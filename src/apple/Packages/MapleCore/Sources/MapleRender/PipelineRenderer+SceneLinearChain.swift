import Foundation
import OSLog
import RawPipeline

extension PipelineRenderer {
  /// Run the Rust per-tick scene-linear chain (white_balance → tone →
  /// vibrance → saturation → clarity → texture → dehaze → vignette →
  /// sharpen → nr_luminance → nr_color → AgX) over an already-decoded
  /// f32 RGBA buffer.
  ///
  /// Input data layout: packed f32 RGBA, row-major, 16 bytes/pixel,
  /// `extendedLinearITUR_2020` colourspace, straight alpha.
  ///
  /// Output is the same dimensions / layout, post-AgX
  /// (`DisplayLinearRec2020`, [0,1]) when `params.skip_agx == 0`, or
  /// scene-linear (`SceneLinearRec2020`) when `skip_agx != 0`. The
  /// caller wraps it straight back into a `CIImage` — nothing runs
  /// between this call and the display encode any more (#1043 retired
  /// the post-AgX sharpen / nr_color Metal kernels).
  ///
  /// Architectural intent: the per-stage Metal kernel chain on the
  /// Apple side was a duplicate implementation of the canonical Rust
  /// pipeline. This entry calls the Rust functions directly so Apple
  /// and Rust can never drift — see
  /// `pipeline::apply_scene_linear_chain_f32` in raw-core.
  ///
  /// Migrated from fp16 to f32 in #487: the fp16 entry silently
  /// round-tripped the scene buffer through 16-bit precision every
  /// slider tick, undoing the f32 storage win of #482. The f32 entry
  /// keeps the working precision intact end-to-end through the chain.
  ///
  /// `inputBytes` must be exactly `16 * width * height` bytes (each
  /// pixel = 4 f32 lanes). Throws on size mismatch or chain failure.
  public static func applySceneLinearChain(
    inputBytes: Data,
    width: Int,
    height: Int,
    params: MapleAdjustmentParams,
    noiseProfile: [Float]? = nil,
    localAdjustments: [LocalAdjustment] = []
  ) throws -> Data {
    let lanes = width * height * 4
    let expectedBytes = lanes * MemoryLayout<Float>.size
    guard inputBytes.count == expectedBytes else {
      throw PipelineError.renderFailed(
        code: 9,
        message:
          "applySceneLinearChain: input \(inputBytes.count) bytes != expected \(expectedBytes)"
      )
    }
    var output = Data(count: expectedBytes)
    // `noiseProfile` must outlive the FFI call. Pin it via
    // `withUnsafeBufferPointer` so the closure captures the live pointer;
    // the outer closure chain keeps `noiseProfile` alive for the duration.
    let rc: Int32 = try withChainPointers(
      params, noiseProfile: noiseProfile, localAdjustments: localAdjustments
    ) { bound in
      var p = bound
      return try output.withUnsafeMutableBytes { outBuf -> Int32 in
        let outPtr = outBuf.bindMemory(to: Float.self).baseAddress!
        return inputBytes.withUnsafeBytes { inBuf -> Int32 in
          let inPtr = inBuf.bindMemory(to: Float.self).baseAddress!
          return maple_apply_scene_linear_chain_f32(
            inPtr, UInt32(width), UInt32(height),
            &p,
            outPtr
          )
        }
      }
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    return output
  }

  /// Yield `params` with BOTH borrowed-pointer tails bound for the
  /// duration of `body`: the noise profile and the local-adjustment layer
  /// stack, the latter encoded with the same 32-float record
  /// `raw_core::types::layers_to_flat` reads (`LocalAdjustmentFlat`).
  ///
  /// Both arrays are built and kept alive HERE, wrapping the FFI call —
  /// the struct only borrows them, so anything the caller built and
  /// returned would dangle before the render ran.
  ///
  /// #3338: nothing in the Apple shell ever populated
  /// `local_adjustments_ptr`/`_len`, so every mask reached raw-core as an
  /// empty layer list. Masks round-tripped through the model and the
  /// sidecar and changed no pixels.
  static func withChainPointers<R>(
    _ params: MapleAdjustmentParams,
    noiseProfile: [Float]?,
    localAdjustments: [LocalAdjustment],
    _ body: (MapleAdjustmentParams) throws -> R
  ) rethrows -> R {
    let flat = localAdjustments.isEmpty ? [] : LocalAdjustmentFlat.toFlat(localAdjustments)
    return try withOptionalUnsafeBufferPointer(noiseProfile) { npBuf in
      try flat.withUnsafeBufferPointer { laBuf in
        var p = params
        if let npBuf {
          p.noise_profile_ptr = npBuf.baseAddress
          p.noise_profile_len = UInt32(npBuf.count)
        }
        if !flat.isEmpty {
          p.local_adjustments_ptr = laBuf.baseAddress
          p.local_adjustments_len = UInt(laBuf.count)
        }
        return try body(p)
      }
    }
  }

  /// Helper: invoke `body` with an `UnsafeBufferPointer<T>?` scoped to
  /// the lifetime of `array`. Passes `nil` when `array` is nil.
  private static func withOptionalUnsafeBufferPointer<T, R>(
    _ array: [T]?,
    body: (UnsafeBufferPointer<T>?) throws -> R
  ) rethrows -> R {
    guard let array else { return try body(nil) }
    return try array.withUnsafeBufferPointer { try body($0) }
  }

  /// Apply raw-core's canonical display **encode** to a post-AgX
  /// **display-linear Rec.2020** f32 RGBA buffer: hue-preserving Oklab
  /// gamut compression (`rec2020_to_srgb`, #438) + `srgb_gamma_encode`.
  /// Returns **sRGB-gamma-encoded sRGB-primary** f32 RGBA at the same
  /// dimensions / layout (16 bytes/pixel, straight alpha).
  ///
  /// This is the #877 fix: the Apple canvas previously reached sRGB
  /// implicitly at the CoreImage `createCGImage` boundary, which clamps
  /// the Rec.2020→sRGB matrix output per-channel rather than performing
  /// the Oklab chroma compression the CPU/CLI reference uses — so
  /// saturated wide-gamut greens clipped and diverged (#871). Running
  /// this entry as the explicit encode (then tagging the result sRGB)
  /// makes the canvas gamut-correct by construction, and lands the buffer
  /// in the sRGB-gamma-encoded sRGB-primary space the Auto Profile cube
  /// was fit/baked in.
  ///
  /// `inputBytes` must be exactly `16 * width * height` bytes. Throws on
  /// size mismatch or FFI failure.
  public static func encodeDisplaySRGB(
    inputBytes: Data,
    width: Int,
    height: Int
  ) throws -> Data {
    // Same zero-dimension guard as `encodeDisplay` / `applyChainAndEncodeDisplay`
    // (Copilot review on #3239 — pre-existing gap on this function
    // specifically, fixed alongside its new P3-aware sibling): without
    // this, a 0×0 caller would pass the size check below with an empty
    // `inputBytes`, and `Data(count: 0)`'s nil `baseAddress` would trap
    // the force unwraps.
    guard width > 0, height > 0 else {
      throw PipelineError.renderFailed(
        code: 2,
        message: "encodeDisplaySRGB: zero dimension width=\(width) height=\(height)"
      )
    }
    let lanes = width * height * 4
    let expectedBytes = lanes * MemoryLayout<Float>.size
    guard inputBytes.count == expectedBytes else {
      throw PipelineError.renderFailed(
        code: 9,
        message: "encodeDisplaySRGB: input \(inputBytes.count) bytes != expected \(expectedBytes)"
      )
    }
    var output = Data(count: expectedBytes)
    let rc = output.withUnsafeMutableBytes { outBuf -> Int32 in
      let outPtr = outBuf.bindMemory(to: Float.self).baseAddress!
      return inputBytes.withUnsafeBytes { inBuf -> Int32 in
        let inPtr = inBuf.bindMemory(to: Float.self).baseAddress!
        return maple_encode_display_srgb_f32(
          inPtr, UInt32(width), UInt32(height), outPtr
        )
      }
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    return output
  }

  /// P3-aware sibling of `encodeDisplaySRGB` (#3190), via
  /// `maple_encode_display_f32`. Identical contract, plus `targetPrimaries`
  /// (`CanvasColorSpace.wireValue`: `0` = sRGB, `1` = Display P3) selecting
  /// which primaries' hull the Oklab gamut compression targets. Returns
  /// display-gamma-encoded f32 RGBA in THAT primaries space — the caller
  /// must tag the resulting `CIImage` to match (sRGB tag for `0`, Display
  /// P3 tag for `1`), not always sRGB.
  ///
  /// Rejects a `targetPrimaries` outside `CanvasColorSpace`'s two wire
  /// values (`0`/`1`) rather than letting the Rust side's defensive
  /// `TargetPrimaries::from_u32` silently coerce an invalid caller value
  /// to sRGB (Copilot review on #3239) — a Swift-side bug that passes the
  /// wrong constant should surface here, not render silently wrong.
  public static func encodeDisplay(
    inputBytes: Data,
    width: Int,
    height: Int,
    targetPrimaries: UInt32
  ) throws -> Data {
    // Zero/negative dims must fail HERE, not at the buffer pointers below
    // (Copilot review on #3239, same reasoning `applyChainAndEncodeDisplay`
    // already documents): with width or height 0, `expectedBytes` is 0, an
    // empty `inputBytes` would pass the size check, and `Data(count: 0)`
    // yields a nil `baseAddress` — the force unwraps below would trap.
    guard width > 0, height > 0 else {
      throw PipelineError.renderFailed(
        code: 2,
        message: "encodeDisplay: zero dimension width=\(width) height=\(height)"
      )
    }
    guard
      targetPrimaries == CanvasColorSpace.srgb.wireValue
        || targetPrimaries == CanvasColorSpace.displayP3.wireValue
    else {
      throw PipelineError.renderFailed(
        code: 2,
        message: "encodeDisplay: unsupported targetPrimaries=\(targetPrimaries)"
      )
    }
    let lanes = width * height * 4
    let expectedBytes = lanes * MemoryLayout<Float>.size
    guard inputBytes.count == expectedBytes else {
      throw PipelineError.renderFailed(
        code: 9,
        message: "encodeDisplay: input \(inputBytes.count) bytes != expected \(expectedBytes)"
      )
    }
    var output = Data(count: expectedBytes)
    let rc = output.withUnsafeMutableBytes { outBuf -> Int32 in
      let outPtr = outBuf.bindMemory(to: Float.self).baseAddress!
      return inputBytes.withUnsafeBytes { inBuf -> Int32 in
        let inPtr = inBuf.bindMemory(to: Float.self).baseAddress!
        return maple_encode_display_f32(
          inPtr, UInt32(width), UInt32(height), targetPrimaries, outPtr
        )
      }
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    return output
  }

  /// #2092 — fused per-tick entry: `applySceneLinearChain` followed by
  /// `encodeDisplaySRGB` in ONE FFI call over ONE input/output buffer,
  /// via `maple_apply_chain_and_encode_display_f32`. The Rust side calls
  /// the exact same two functions the two-step Swift path calls
  /// (`maple_apply_scene_linear_chain_f32` then
  /// `maple_encode_display_srgb_f32`), back-to-back through an
  /// internal Rust-owned intermediate buffer — no Swift-side CIImage
  /// wrap/readback between the two stages. See
  /// `raw-ffi/src/scene_linear_chain_fused.rs` for the Rust entry and
  /// its byte-identity unit tests.
  ///
  /// Caller contract mirrors `applySceneLinearChain` / `encodeDisplaySRGB`
  /// exactly: `inputBytes` must be `16 * width * height` bytes
  /// (`extendedLinearITUR_2020` scene-linear f32 RGBA), output is the
  /// same size, sRGB-gamma-encoded sRGB-primary f32 RGBA. Throws with
  /// the SAME error codes the two-step calls would produce for the
  /// stage that actually failed (the fused entry propagates the
  /// underlying stage's rc unchanged) — callers that fall back to the
  /// two-step path on failure see no new failure modes.
  ///
  /// ONLY valid to call when nothing runs between the chain and the
  /// encode for this tick — see `ImageEditPipeline`'s call site for the
  /// sharpen/nr_color identity gate that makes this true.
  public static func applyChainAndEncodeDisplay(
    inputBytes: Data,
    width: Int,
    height: Int,
    params: MapleAdjustmentParams,
    noiseProfile: [Float]? = nil,
    localAdjustments: [LocalAdjustment] = []
  ) throws -> Data {
    // Zero/negative dims must fail HERE, not at the buffer pointers below
    // (PR #2095 review): with width or height 0, `expectedBytes` is 0, an
    // empty `inputBytes` would pass the size check, and `Data(count: 0)`
    // yields a nil `baseAddress` — the force unwraps below would trap.
    // The call site (`applyChainAndEncodeViaFusedFFI`) already guards
    // w > 0 / h > 0, but this wrapper is a public API of its own. Code 2
    // mirrors the Rust entry's own zero-dimension rc.
    guard width > 0, height > 0 else {
      throw PipelineError.renderFailed(
        code: 2,
        message: "applyChainAndEncodeDisplay: zero dimension width=\(width) height=\(height)"
      )
    }
    let lanes = width * height * 4
    let expectedBytes = lanes * MemoryLayout<Float>.size
    guard inputBytes.count == expectedBytes else {
      throw PipelineError.renderFailed(
        code: 9,
        message:
          "applyChainAndEncodeDisplay: input \(inputBytes.count) bytes != expected \(expectedBytes)"
      )
    }
    // Non-empty by construction: width > 0 && height > 0 (guarded above)
    // ⇒ expectedBytes > 0 ⇒ both `output` and `inputBytes` have non-nil
    // base addresses, so the `baseAddress!` unwraps below cannot trap.
    var output = Data(count: expectedBytes)
    // Same noise-profile pinning pattern as `applySceneLinearChain`.
    let rc: Int32 = try withChainPointers(
      params, noiseProfile: noiseProfile, localAdjustments: localAdjustments
    ) { bound in
      var p = bound
      return try output.withUnsafeMutableBytes { outBuf -> Int32 in
        let outPtr = outBuf.bindMemory(to: Float.self).baseAddress!
        return inputBytes.withUnsafeBytes { inBuf -> Int32 in
          let inPtr = inBuf.bindMemory(to: Float.self).baseAddress!
          return maple_apply_chain_and_encode_display_f32(
            inPtr, UInt32(width), UInt32(height),
            &p,
            outPtr
          )
        }
      }
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    return output
  }

  /// P3-aware sibling of `applyChainAndEncodeDisplay` (#3190), via
  /// `maple_apply_chain_and_encode_display_target_f32`. Identical
  /// contract, plus `targetPrimaries` selecting the ENCODE stage's target
  /// primaries — independent of `params.target_primaries`, which the
  /// caller must keep at `0` (sRGB) so the chain stage never runs its own
  /// inline conversion (see the Rust entry's module doc for why reusing
  /// `params.target_primaries` for both would double-convert).
  public static func applyChainAndEncodeDisplayTarget(
    inputBytes: Data,
    width: Int,
    height: Int,
    params: MapleAdjustmentParams,
    targetPrimaries: UInt32,
    noiseProfile: [Float]? = nil,
    localAdjustments: [LocalAdjustment] = []
  ) throws -> Data {
    guard width > 0, height > 0 else {
      throw PipelineError.renderFailed(
        code: 2,
        message: "applyChainAndEncodeDisplayTarget: zero dimension width=\(width) height=\(height)"
      )
    }
    // Same rejection as `encodeDisplay` — do not let an invalid Swift-side
    // caller value fall through to Rust's defensive sRGB coercion
    // (Copilot review on #3239).
    guard
      targetPrimaries == CanvasColorSpace.srgb.wireValue
        || targetPrimaries == CanvasColorSpace.displayP3.wireValue
    else {
      throw PipelineError.renderFailed(
        code: 2,
        message: "applyChainAndEncodeDisplayTarget: unsupported targetPrimaries=\(targetPrimaries)"
      )
    }
    let lanes = width * height * 4
    let expectedBytes = lanes * MemoryLayout<Float>.size
    guard inputBytes.count == expectedBytes else {
      throw PipelineError.renderFailed(
        code: 9,
        message:
          "applyChainAndEncodeDisplayTarget: input \(inputBytes.count) bytes != expected \(expectedBytes)"
      )
    }
    var output = Data(count: expectedBytes)
    let rc: Int32 = try withChainPointers(
      params, noiseProfile: noiseProfile, localAdjustments: localAdjustments
    ) { bound in
      var p = bound
      return try output.withUnsafeMutableBytes { outBuf -> Int32 in
        let outPtr = outBuf.bindMemory(to: Float.self).baseAddress!
        return inputBytes.withUnsafeBytes { inBuf -> Int32 in
          let inPtr = inBuf.bindMemory(to: Float.self).baseAddress!
          return maple_apply_chain_and_encode_display_target_f32(
            inPtr, UInt32(width), UInt32(height),
            &p,
            targetPrimaries,
            outPtr
          )
        }
      }
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    return output
  }

  // `applyChainAndEncodeDisplayScoped` lives in `PipelineRenderer+Scoped.swift`
  // (file-size budget, #3251).
}
