import Foundation
import OSLog
import RawPipeline

extension PipelineRenderer {
  // MARK: Histogram (local — bytes source)

  /// Compute a 3×256 RGB histogram of the developed image from in-memory RAW
  /// bytes, mirroring what the Self-Hosted server returns from
  /// `GET /api/assets/:id/histogram` — but entirely on-device, so local
  /// (filesystem) and PhotoKit assets get a real histogram without a server.
  ///
  /// - Parameters:
  ///   - rawBytes: Full RAW file bytes. Copied into the Rust decoder.
  ///   - hint: RAW extension hint without the dot (e.g. `"dng"`). Empty is
  ///           allowed — the decoder falls back to content sniffing.
  ///   - xmpDocument: The XMP sidecar *document text* (not a path) for the
  ///                  adjustments to apply, typically
  ///                  `XMPSerializer.serialize(model:culling:)` so the
  ///                  histogram reflects the live in-memory edit. `nil` uses
  ///                  `AdjustmentModel::default()`.
  ///   - quality: `.preview` (default) runs the half-res demosaic — a
  ///              histogram is a statistical reduction, so it is visually
  ///              identical and ~4× cheaper than `.full`, which keeps the
  ///              on-edit-settle recompute light.
  /// - Returns: The unnormalised RGB counts (same shape as `RGBHistogram`).
  /// - Throws: `PipelineError` on a non-zero FFI status.
  public static func histogram(
    rawBytes: Data,
    hint: String,
    xmpDocument: String?,
    quality: Quality = .preview
  ) throws -> RGBHistogram {
    guard let hintCStr = hint.cString(using: .utf8) else {
      throw PipelineError.hintEncodingError(hint)
    }
    // `[UInt32]` storage is u32-aligned, which the FFI requires for the
    // `from_raw_parts_mut` write on the Rust side.
    var bins = [UInt32](repeating: 0, count: 768)
    let xmpCChars: [CChar]? = xmpDocument?.cString(using: .utf8)
    let rc: Int32 = rawBytes.withUnsafeBytes { (buf: UnsafeRawBufferPointer) -> Int32 in
      let base = buf.baseAddress?.assumingMemoryBound(to: UInt8.self)
      return hintCStr.withUnsafeBufferPointer { hintPtr -> Int32 in
        bins.withUnsafeMutableBufferPointer { binsPtr -> Int32 in
          let binsBase = binsPtr.baseAddress  // capture the pointer value, not the inout `binsPtr`
          let call: (UnsafePointer<CChar>?) -> Int32 = { xmpPtr in
            maple_histogram_bytes(
              base, UInt(buf.count), hintPtr.baseAddress, xmpPtr,
              quality.rawValue, binsBase
            )
          }
          if let xmpCChars {
            return xmpCChars.withUnsafeBufferPointer { call($0.baseAddress) }
          } else {
            return call(nil)
          }
        }
      }
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    return RGBHistogram(
      r: bins[0..<256].map(Int.init),
      g: bins[256..<512].map(Int.init),
      b: bins[512..<768].map(Int.init)
    )
  }

  // MARK: Scene-linear render (Plan 1 FFI split)

  /// Render a RAW file to a Rec.2020 fp16 RGBA scene-linear buffer.
  /// The Apple consumer is expected to import the buffer as a CIImage
  /// tagged `CGColorSpace.extendedLinearITUR_2020` and apply a view
  /// transform (AgX) + gamut convert (Rec.2020 → sRGB) downstream.
  ///
  /// Plan 1 wire — see
  /// .archived-plans/plans/2026-04-24-ffi-split-plan-1.md.
  /// `cancel` (#951) is an optional cooperative cancellation flag. When the
  /// host flips it mid-render, the Rust develop chain unwinds inside the
  /// expensive stages and this throws `PipelineError.cancelled`. Pass `nil`
  /// for the legacy never-cancel behaviour (bit-identical output). The caller
  /// must keep the `CancelFlag` alive for the whole call (it holds the Rust
  /// allocation the worker reads).
  public static func renderSceneLinear(
    rawPath: URL,
    xmpPath: URL? = nil,
    quality: Quality = .full,
    profileOverride: Profile? = nil,
    autoExposureOverride: AutoExposureMode? = nil,
    cancel: CancelFlag? = nil
  ) throws -> MapleSceneLinearImageData {
    // Apple-GPU strip lives in Swift (ticket #124). The temp XMP
    // carries only the fields the Rust decode should bake; the
    // Metal chain re-applies the rest at the slider tick.
    // `profileOverride` (#871) forces the LIVE profile into the temp
    // XMP so the decode's auto-exposure-Off-when-Auto decision tracks
    // the user's current selection, not the debounced sidecar.
    // `autoExposureOverride` (#1387) mirrors that for `auto_exposure`
    // itself — see `RawCoreBridge.applyOverrides`.
    try RawCoreBridge.withStrippedXMP(
      xmpPath, profileOverride: profileOverride, autoExposureOverride: autoExposureOverride
    ) { strippedXMP in
      try rawPath.withPathCString { rawCStr in
        if let strippedXMP {
          return try strippedXMP.withPathCString { xmpCStr in
            try _renderSceneLinear(
              rawCStr: rawCStr, xmpCStr: xmpCStr, quality: quality, cancel: cancel)
          }
        } else {
          return try _renderSceneLinear(
            rawCStr: rawCStr, xmpCStr: nil, quality: quality, cancel: cancel)
        }
      }
    }
  }

  public static func renderSceneLinear(
    rawBytes: Data,
    hint: String,
    xmpPath: URL? = nil,
    quality: Quality = .full,
    profileOverride: Profile? = nil,
    autoExposureOverride: AutoExposureMode? = nil,
    cancel: CancelFlag? = nil
  ) throws -> MapleSceneLinearImageData {
    guard let hintCStr = hint.cString(using: .utf8) else {
      throw PipelineError.hintEncodingError(hint)
    }
    return try RawCoreBridge.withStrippedXMP(
      xmpPath, profileOverride: profileOverride, autoExposureOverride: autoExposureOverride
    ) { strippedXMP in
      try rawBytes.withUnsafeBytes { (buf: UnsafeRawBufferPointer) in
        let base = buf.baseAddress?.assumingMemoryBound(to: UInt8.self)
        if let strippedXMP {
          return try strippedXMP.withPathCString { xmpCStr in
            try _renderSceneLinearBytes(
              ptr: base, len: buf.count,
              hintCStr: hintCStr, xmpCStr: xmpCStr, quality: quality, cancel: cancel
            )
          }
        } else {
          return try _renderSceneLinearBytes(
            ptr: base, len: buf.count,
            hintCStr: hintCStr, xmpCStr: nil, quality: quality, cancel: cancel
          )
        }
      }
    }
  }

  // MARK: Scene-linear sized render (Plan 1 v2 — viewport-sized FFI)

  /// Sized scene-linear render — caps the long edge at `maxLongEdge`,
  /// preserves aspect ratio, never upscales. Per ticket 06 § Technical
  /// Requirements (Swift). Plan 1 v2 — the editor's first Rust-backed
  /// open routes through this when `previewSize` is known. The returned
  /// buffer is Rec.2020 fp16 RGBA at the target dimensions, rotated
  /// per the source RAW's EXIF orientation.
  public static func renderSceneLinearSized(
    rawPath: URL,
    xmpPath: URL? = nil,
    quality: Quality = .preview,
    maxLongEdge: UInt32,
    profileOverride: Profile? = nil,
    autoExposureOverride: AutoExposureMode? = nil,
    cancel: CancelFlag? = nil
  ) throws -> MapleSceneLinearImageData {
    try RawCoreBridge.withStrippedXMP(
      xmpPath, profileOverride: profileOverride, autoExposureOverride: autoExposureOverride
    ) { strippedXMP in
      try rawPath.withPathCString { rawCStr in
        if let strippedXMP {
          return try strippedXMP.withPathCString { xmpCStr in
            try _renderSceneLinearSized(
              rawCStr: rawCStr, xmpCStr: xmpCStr,
              quality: quality, maxLongEdge: maxLongEdge, cancel: cancel
            )
          }
        } else {
          return try _renderSceneLinearSized(
            rawCStr: rawCStr, xmpCStr: nil,
            quality: quality, maxLongEdge: maxLongEdge, cancel: cancel
          )
        }
      }
    }
  }

  public static func renderSceneLinearSized(
    rawBytes: Data,
    hint: String,
    xmpPath: URL? = nil,
    quality: Quality = .preview,
    maxLongEdge: UInt32,
    profileOverride: Profile? = nil,
    autoExposureOverride: AutoExposureMode? = nil,
    cancel: CancelFlag? = nil
  ) throws -> MapleSceneLinearImageData {
    guard let hintCStr = hint.cString(using: .utf8) else {
      throw PipelineError.hintEncodingError(hint)
    }
    return try RawCoreBridge.withStrippedXMP(
      xmpPath, profileOverride: profileOverride, autoExposureOverride: autoExposureOverride
    ) { strippedXMP in
      try rawBytes.withUnsafeBytes { (buf: UnsafeRawBufferPointer) in
        let base = buf.baseAddress?.assumingMemoryBound(to: UInt8.self)
        if let strippedXMP {
          return try strippedXMP.withPathCString { xmpCStr in
            try _renderSceneLinearSizedBytes(
              ptr: base, len: buf.count, hintCStr: hintCStr,
              xmpCStr: xmpCStr, quality: quality, maxLongEdge: maxLongEdge, cancel: cancel
            )
          }
        } else {
          return try _renderSceneLinearSizedBytes(
            ptr: base, len: buf.count, hintCStr: hintCStr,
            xmpCStr: nil, quality: quality, maxLongEdge: maxLongEdge, cancel: cancel
          )
        }
      }
    }
  }
}
