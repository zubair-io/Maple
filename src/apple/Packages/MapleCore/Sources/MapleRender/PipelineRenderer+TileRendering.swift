import Foundation
import OSLog
import RawPipeline

extension PipelineRenderer {
  // MARK: - Tile rendering (Plan 3 — Ticket 06 M4)

  /// Open a RAW + optional XMP sidecar into an opaque, Sendable
  /// handle that caches the rawler-decoded mosaic and parsed
  /// adjustment model. Subsequent calls to `renderTile(handle:...)`
  /// against the returned handle skip both the rawler decode and the
  /// XMP parse — the architectural prerequisite for tile-based deep
  /// zoom (Plan 3 Task 5 builds the actor-isolated cache on top of
  /// this).
  ///
  /// The returned `MapleRawHandle` owns the C-allocated state; its
  /// `deinit` calls `maple_close_raw_handle`. Drop the reference (or
  /// let the cache evict it) to release ~30-300 MB of decoded mosaic.
  public static func openRawHandle(
    rawPath: URL,
    xmpPath: URL? = nil
  ) throws -> MapleRawHandle {
    // The handle caches the parsed model, so the strip cost is paid
    // once per open — every subsequent tile render reuses the
    // already-stripped state.
    try RawCoreBridge.withStrippedXMP(xmpPath) { strippedXMP in
      try rawPath.withPathCString { rawCStr in
        if let strippedXMP {
          return try strippedXMP.withPathCString { xmpCStr in
            try _openRawHandle(rawCStr: rawCStr, xmpCStr: xmpCStr)
          }
        } else {
          return try _openRawHandle(rawCStr: rawCStr, xmpCStr: nil)
        }
      }
    }
  }

  /// Open a RAW handle from the live in-memory adjustment model. The model
  /// is stripped to the decode-baked fields before serialization, matching
  /// the whole-image Apple decode contract without waiting for the
  /// debounced XMP sidecar write to land.
  public static func openRawHandle(
    rawPath: URL,
    model: AdjustmentModel,
    profileOverride: Profile? = nil,
    autoExposureOverride: AutoExposureMode? = nil
  ) throws -> MapleRawHandle {
    try RawCoreBridge.withStrippedModelXMP(
      model,
      profileOverride: profileOverride,
      autoExposureOverride: autoExposureOverride
    ) { strippedXMP in
      try rawPath.withPathCString { rawCStr in
        if let strippedXMP {
          return try strippedXMP.withPathCString { xmpCStr in
            try _openRawHandle(rawCStr: rawCStr, xmpCStr: xmpCStr)
          }
        }
        return try _openRawHandle(rawCStr: rawCStr, xmpCStr: nil)
      }
    }
  }

  /// Bytes-variant of `openRawHandle` — for sources that don't expose
  /// a filesystem URL (PhotoKit, network-source codepaths). `hint` is
  /// the extension without the leading dot (e.g. `"dng"`).
  public static func openRawHandle(
    rawBytes: Data,
    hint: String,
    xmpPath: URL? = nil
  ) throws -> MapleRawHandle {
    guard let hintCStr = hint.cString(using: .utf8) else {
      throw PipelineError.hintEncodingError(hint)
    }
    return try RawCoreBridge.withStrippedXMP(xmpPath) { strippedXMP in
      try rawBytes.withUnsafeBytes { (buf: UnsafeRawBufferPointer) in
        let base = buf.baseAddress?.assumingMemoryBound(to: UInt8.self)
        if let strippedXMP {
          return try strippedXMP.withPathCString { xmpCStr in
            try _openRawHandleBytes(
              ptr: base, len: buf.count,
              hintCStr: hintCStr, xmpCStr: xmpCStr
            )
          }
        } else {
          return try _openRawHandleBytes(
            ptr: base, len: buf.count,
            hintCStr: hintCStr, xmpCStr: nil
          )
        }
      }
    }
  }

  /// Render a tile against an existing handle. The source rectangle
  /// is in display-oriented full-image coordinates; the Rust tile entry
  /// maps it into sensor axes and applies EXIF orientation internally.
  /// The returned tile is in the same oriented coordinate space (matching
  /// the unsized scene-linear FFI's output convention). Output is fp16 RGBA in
  /// Rec.2020 scene-linear, alpha = 1.0.
  ///
  /// Throws `PipelineError.renderFailed`. Notable codes (mirroring the
  /// Rust FFI):
  ///   - 9: bad geometry (any of `srcW`/`srcH`/`outW`/`outH` is 0)
  ///   - 10: model not tile-compatible (dehaze, vignette, deep denoise,
  ///         a non-identity local adjustment, or capture sharpening active — #1084 /
  ///         #1105 / #1109); fall back to the non-tile refine
  ///   - 11: upscale attempt (out > src) — tile path is downscale-only
  ///   - 12: mismatched aspect — `outW/outH` aspect must match
  ///         `srcW/srcH` aspect (the tile path's downsampler is
  ///         long-edge driven, not two-axis)
  ///
  /// `decodedTemperature`/`decodedTint` (#1725 band fix): when both are
  /// non-nil, the tile's WB stage applies `model.temperature`/`model.tint`
  /// as a DELTA vs. `(decodedTemperature, decodedTint)` — the same
  /// contract `applySceneLinearChainViaFFI`'s `decodedTemperature`/
  /// `decodedTint` use — so a tile rendered at `model.temperature ==
  /// decodedTemperature` is IDENTITY, matching an unedited-open live
  /// frame instead of shifting away from it. `nil` (the default) sends
  /// the `0.0`/`0.0` sentinel, preserving the legacy ABSOLUTE `resolve_wb`
  /// + `apply` behavior — correct for handles opened with `xmpPath: nil`
  /// (callers which carry no edits, so ABSOLUTE and DELTA already agree
  /// at the default model).
  public static func renderTile(
    handle: MapleRawHandle,
    srcX: UInt32, srcY: UInt32, srcW: UInt32, srcH: UInt32,
    outW: UInt32, outH: UInt32,
    quality: Quality = .full,
    decodedTemperature: Double? = nil,
    decodedTint: Double? = nil
  ) throws -> MapleSceneLinearImageData {
    var buf = MapleSceneLinearBuffer(
      fp16_rgba: nil, len_bytes: 0, channels: 0,
      bytes_per_pixel: 0, width: 0, height: 0
    )
    let rc = maple_render_handle_scene_linear_tile(
      handle.pointer,
      srcX, srcY, srcW, srcH,
      outW, outH,
      quality.rawValue,
      // 0.0 is the FFI sentinel for "no decoded WB anchor" (the C side
      // treats `decoded_temperature > 0.0` as "use it"; Kelvin bottoms
      // out at 2000, so 0.0 is safely out of range).
      Float(decodedTemperature ?? 0.0),
      Float(decodedTint ?? 0.0),
      &buf
    )
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    defer { maple_free_scene_linear_buffer(&buf) }
    guard buf.len_bytes > 0, let ptr = buf.fp16_rgba else {
      throw PipelineError.renderFailed(code: Int(rc), message: "empty tile buffer")
    }
    let data = mapleStage("decode result copy") {
      Data(bytes: ptr, count: Int(buf.len_bytes))
    }
    // fp16 tile path — MapleSceneLinearBuffer carries no noise profile.
    return MapleSceneLinearImageData(
      width: Int(buf.width),
      height: Int(buf.height),
      channels: Int(buf.channels),
      bytesPerPixel: Int(buf.bytes_per_pixel),
      pixels: data,
      noiseProfile: nil,
      iso: 0
    )
  }

  /// f32 (16 B/px) counterpart to `renderTile(handle:...)`. The
  /// native-detail tile-refinement path (`NativeDetailRenderer`) uses this
  /// so its working precision matches the whole-image scene-linear path's
  /// f32 (`ImageEditPipeline`, #487) instead of the fp16 the tile path
  /// shipped — a precision-tier divergence that could bias shadows / band
  /// the AgX shoulder in the zoomed-in tile vs the full image (#1945). Same
  /// #1725 WB delta-anchor contract as the fp16 overload.
  public static func renderTileF32(
    handle: MapleRawHandle,
    srcX: UInt32, srcY: UInt32, srcW: UInt32, srcH: UInt32,
    outW: UInt32, outH: UInt32,
    quality: Quality = .full,
    decodedTemperature: Double? = nil,
    decodedTint: Double? = nil
  ) throws -> MapleSceneLinearImageData {
    var buf = MapleSceneLinearBufferF32()
    let rc = maple_render_handle_scene_linear_tile_f32(
      handle.pointer,
      srcX, srcY, srcW, srcH,
      outW, outH,
      quality.rawValue,
      // 0.0 is the FFI sentinel for "no decoded WB anchor" (see the
      // fp16 overload).
      Float(decodedTemperature ?? 0.0),
      Float(decodedTint ?? 0.0),
      &buf
    )
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    defer { maple_free_scene_linear_buffer_f32(&buf) }
    guard buf.len_bytes > 0, let ptr = buf.f32_rgba else {
      throw PipelineError.renderFailed(code: Int(rc), message: "empty tile buffer")
    }
    let data = mapleStage("decode tile f32 result copy") {
      Data(bytes: ptr, count: Int(buf.len_bytes))
    }
    // Tile refinement ignores the buffer's noise/wb-frame fields (it only
    // builds a display CIImage); expose just the pixels + geometry.
    return MapleSceneLinearImageData(
      width: Int(buf.width),
      height: Int(buf.height),
      channels: Int(buf.channels),
      bytesPerPixel: Int(buf.bytes_per_pixel),
      pixels: data,
      noiseProfile: nil,
      iso: 0
    )
  }

  /// AE-gain-aware sibling of `renderTileF32` (#1167/#2070). Binds the new
  /// `maple_render_handle_scene_linear_tile_ae_f32` FFI entry — a distinct
  /// symbol from `maple_render_handle_scene_linear_tile_f32` (kept intact
  /// above) rather than a widened arity, so any caller still compiled
  /// against the old signature keeps working unchanged.
  ///
  /// `aeGain` is the full-image (or sized) decode's exported
  /// `MapleSceneLinearImageData.aeGain` for the SAME model — threading it
  /// through makes a deep-zoom / native-detail tile reproduce the
  /// full-image auto-exposure brightness instead of omitting the stage.
  /// `aeGain == 1.0` reproduces `renderTileF32`'s output bit-for-bit (the
  /// Rust FFI's documented no-op case — Auto-profile buffers, whose decode
  /// contract disables AE, always export `1.0` here, so this is a no-op
  /// for Auto and only changes output for Neutral/ACR-Match). Same #1725
  /// WB delta-anchor contract as the other tile overloads.
  public static func renderTileF32(
    handle: MapleRawHandle,
    srcX: UInt32, srcY: UInt32, srcW: UInt32, srcH: UInt32,
    outW: UInt32, outH: UInt32,
    quality: Quality = .full,
    decodedTemperature: Double? = nil,
    decodedTint: Double? = nil,
    aeGain: Float
  ) throws -> MapleSceneLinearImageData {
    var buf = MapleSceneLinearBufferF32()
    let rc = maple_render_handle_scene_linear_tile_ae_f32(
      handle.pointer,
      srcX, srcY, srcW, srcH,
      outW, outH,
      quality.rawValue,
      // 0.0 is the FFI sentinel for "no decoded WB anchor" (see the
      // fp16 overload).
      Float(decodedTemperature ?? 0.0),
      Float(decodedTint ?? 0.0),
      aeGain,
      &buf
    )
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    defer { maple_free_scene_linear_buffer_f32(&buf) }
    guard buf.len_bytes > 0, let ptr = buf.f32_rgba else {
      throw PipelineError.renderFailed(code: Int(rc), message: "empty tile buffer")
    }
    let data = mapleStage("decode tile ae f32 result copy") {
      Data(bytes: ptr, count: Int(buf.len_bytes))
    }
    // Tile refinement ignores the buffer's noise/wb-frame fields (it only
    // builds a display CIImage); expose just the pixels + geometry.
    return MapleSceneLinearImageData(
      width: Int(buf.width),
      height: Int(buf.height),
      channels: Int(buf.channels),
      bytesPerPixel: Int(buf.bytes_per_pixel),
      pixels: data,
      noiseProfile: nil,
      iso: 0
    )
  }

  /// A tile of the handle's capture result (#5377,
  /// `maple_render_handle_capture_tile_f32`): f32 RGBA in the fixed as-shot
  /// basis, with no white balance, camera profile or exposure gain applied.
  /// The per-tick chain renders it with the whole-image capture decode's
  /// creative stage.
  public static func renderCaptureTileF32(
    handle: MapleRawHandle,
    srcX: UInt32, srcY: UInt32, srcW: UInt32, srcH: UInt32,
    outW: UInt32, outH: UInt32,
    quality: Quality = .full
  ) throws -> MapleSceneLinearImageData {
    var buf = MapleSceneLinearBufferF32()
    let rc = maple_render_handle_capture_tile_f32(
      handle.pointer, srcX, srcY, srcW, srcH, outW, outH, quality.rawValue, &buf)
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    defer { maple_free_scene_linear_buffer_f32(&buf) }
    guard buf.len_bytes > 0, let ptr = buf.f32_rgba else {
      throw PipelineError.renderFailed(code: Int(rc), message: "empty capture tile buffer")
    }
    let data = mapleStage("capture tile f32 result copy") {
      Data(bytes: ptr, count: Int(buf.len_bytes))
    }
    return MapleSceneLinearImageData(
      width: Int(buf.width),
      height: Int(buf.height),
      channels: Int(buf.channels),
      bytesPerPixel: Int(buf.bytes_per_pixel),
      pixels: data,
      noiseProfile: nil,
      iso: 0,
      nrGridOrigin: SIMD2(buf.nr_grid_origin_x, buf.nr_grid_origin_y)
    )
  }

  /// One-shot tile render directly from a RAW file + optional XMP —
  /// no handle lifecycle. Useful for export / one-off tile renders
  /// where the caller doesn't want to keep the decoded mosaic alive.
  /// Internally calls the Task-2 file-based tile FFI so the rawler
  /// decode happens inline.
  ///
  /// `decodedTemperature`/`decodedTint`: same #1725 delta-anchor contract
  /// as `renderTile(handle:...)` — see that overload's doc comment.
  public static func renderTile(
    rawPath: URL,
    xmpPath: URL? = nil,
    srcX: UInt32, srcY: UInt32, srcW: UInt32, srcH: UInt32,
    outW: UInt32, outH: UInt32,
    quality: Quality = .full,
    decodedTemperature: Double? = nil,
    decodedTint: Double? = nil
  ) throws -> MapleSceneLinearImageData {
    try RawCoreBridge.withStrippedXMP(xmpPath) { strippedXMP in
      try rawPath.withPathCString { rawCStr in
        if let strippedXMP {
          return try strippedXMP.withPathCString { xmpCStr in
            try _renderFileTile(
              rawCStr: rawCStr, xmpCStr: xmpCStr,
              srcX: srcX, srcY: srcY, srcW: srcW, srcH: srcH,
              outW: outW, outH: outH, quality: quality,
              decodedTemperature: decodedTemperature, decodedTint: decodedTint
            )
          }
        } else {
          return try _renderFileTile(
            rawCStr: rawCStr, xmpCStr: nil,
            srcX: srcX, srcY: srcY, srcW: srcW, srcH: srcH,
            outW: outW, outH: outH, quality: quality,
            decodedTemperature: decodedTemperature, decodedTint: decodedTint
          )
        }
      }
    }
  }

  /// Bytes-variant of `renderTile(rawPath:...)` — same one-shot
  /// semantics. `decodedTemperature`/`decodedTint`: same #1725
  /// delta-anchor contract as `renderTile(handle:...)`.
  public static func renderTile(
    rawBytes: Data,
    hint: String,
    xmpPath: URL? = nil,
    srcX: UInt32, srcY: UInt32, srcW: UInt32, srcH: UInt32,
    outW: UInt32, outH: UInt32,
    quality: Quality = .full,
    decodedTemperature: Double? = nil,
    decodedTint: Double? = nil
  ) throws -> MapleSceneLinearImageData {
    guard let hintCStr = hint.cString(using: .utf8) else {
      throw PipelineError.hintEncodingError(hint)
    }
    return try RawCoreBridge.withStrippedXMP(xmpPath) { strippedXMP in
      try rawBytes.withUnsafeBytes { (buf: UnsafeRawBufferPointer) in
        let base = buf.baseAddress?.assumingMemoryBound(to: UInt8.self)
        if let strippedXMP {
          return try strippedXMP.withPathCString { xmpCStr in
            try _renderBytesTile(
              ptr: base, len: buf.count,
              hintCStr: hintCStr, xmpCStr: xmpCStr,
              srcX: srcX, srcY: srcY, srcW: srcW, srcH: srcH,
              outW: outW, outH: outH, quality: quality,
              decodedTemperature: decodedTemperature, decodedTint: decodedTint
            )
          }
        } else {
          return try _renderBytesTile(
            ptr: base, len: buf.count,
            hintCStr: hintCStr, xmpCStr: nil,
            srcX: srcX, srcY: srcY, srcW: srcW, srcH: srcH,
            outW: outW, outH: outH, quality: quality,
            decodedTemperature: decodedTemperature, decodedTint: decodedTint
          )
        }
      }
    }
  }
}
