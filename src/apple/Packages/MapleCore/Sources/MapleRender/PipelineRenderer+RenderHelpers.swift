import Foundation
import OSLog
import RawPipeline

private let pipelineLog = Logger(subsystem: "app.justmaple.aperture", category: "PipelineRenderer")

extension PipelineRenderer {
  // MARK: Private helpers

  static func _render(
    rawCStr: UnsafePointer<CChar>,
    xmpCStr: UnsafePointer<CChar>?,
    quality: Quality
  ) throws -> MapleImageData {
    var buf = MapleImageBuffer(rgb: nil, len: 0, width: 0, height: 0)
    let rc = maple_render_file(rawCStr, xmpCStr, quality.rawValue, &buf)
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    defer { maple_free_buffer(&buf) }

    let byteCount = Int(buf.len)
    let data = mapleStage("decode result copy") {
      Data(bytes: buf.rgb!, count: byteCount)
    }
    return MapleImageData(
      width: Int(buf.width),
      height: Int(buf.height),
      pixels: data
    )
  }

  static func _renderWithFilm(
    rawCStr: UnsafePointer<CChar>,
    xmpCStr: UnsafePointer<CChar>?,
    quality: Quality,
    filmLut: (data: [Float], size: Int, key: UInt32)?
  ) throws -> MapleImageData {
    var buf = MapleImageBuffer(rgb: nil, len: 0, width: 0, height: 0)
    let lut = filmLut?.data ?? []
    let rc: Int32 = lut.withUnsafeBufferPointer { lbuf in
      maple_render_file_with_film(
        rawCStr, xmpCStr, quality.rawValue,
        lbuf.baseAddress, UInt(lbuf.count), UInt32(filmLut?.size ?? 0),
        &buf
      )
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    defer { maple_free_buffer(&buf) }

    let byteCount = Int(buf.len)
    let data = mapleStage("film render result copy") {
      Data(bytes: buf.rgb!, count: byteCount)
    }
    return MapleImageData(
      width: Int(buf.width),
      height: Int(buf.height),
      pixels: data
    )
  }

  static func _renderBytes(
    ptr: UnsafePointer<UInt8>?,
    len: Int,
    hintCStr: [CChar],
    xmpCStr: UnsafePointer<CChar>?,
    quality: Quality
  ) throws -> MapleImageData {
    var buf = MapleImageBuffer(rgb: nil, len: 0, width: 0, height: 0)
    let rc = hintCStr.withUnsafeBufferPointer { hintPtr -> Int32 in
      maple_render_bytes(ptr, UInt(len), hintPtr.baseAddress, xmpCStr, quality.rawValue, &buf)
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    defer { maple_free_buffer(&buf) }

    let byteCount = Int(buf.len)
    guard byteCount > 0, let rgb = buf.rgb else {
      throw PipelineError.renderFailed(code: Int(rc), message: "empty buffer")
    }
    let data = mapleStage("decode result copy") {
      Data(bytes: rgb, count: byteCount)
    }
    return MapleImageData(
      width: Int(buf.width),
      height: Int(buf.height),
      pixels: data
    )
  }

  // MARK: Private helpers — scene-linear

  static func _renderSceneLinear(
    rawCStr: UnsafePointer<CChar>,
    xmpCStr: UnsafePointer<CChar>?,
    quality: Quality,
    cancel: CancelFlag?
  ) throws -> MapleSceneLinearImageData {
    // Zero-filled by the imported C struct's implicit init: no frame and
    // no creative stage until the FFI writes them.
    var capture = MapleCaptureBufferF32()
    let rawPath = String(cString: rawCStr)
    let lastSlash =
      rawPath.lastIndex(of: "/").map { rawPath.index(after: $0) } ?? rawPath.startIndex
    let fileName = String(rawPath[lastSlash...])
    pipelineLog.notice(
      "→ Rust FFI maple_render_file_capture_f32 START: \(fileName, privacy: .public) quality=\(quality.rawValue)"
    )
    // Derive the raw cancel pointer from the live `CancelFlag` AT the call
    // site (#951). `cancel` is held strongly by the caller across this
    // synchronous FFI call, so the Rust worker that reads the pointer never
    // sees freed memory. `nil` ⇒ null ⇒ never-cancel.
    let rc = maple_render_file_capture_f32(
      rawCStr, xmpCStr, quality.rawValue, cancel?.pointer, &capture)
    if rc == Self.rcCancelled {
      throw PipelineError.cancelled
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    defer { maple_free_capture_buffer_f32(&capture) }
    let buf = capture.scene
    guard buf.len_bytes > 0, let ptr = buf.f32_rgba else {
      throw PipelineError.renderFailed(code: Int(rc), message: "empty scene-linear buffer")
    }
    let data = mapleStage("decode result copy") {
      Data(bytes: ptr, count: Int(buf.len_bytes))
    }
    // Sample center pixel of the decoded buffer so we can verify on
    // the user side which pipeline produced this output without
    // having to re-render. f32 RGBA, 16 bytes per pixel.
    let centerOffset =
      (Int(buf.height) / 2) * Int(buf.width) * 16
      + (Int(buf.width) / 2) * 16
    var centerR: Float = 0
    var centerG: Float = 0
    var centerB: Float = 0
    if data.count >= centerOffset + 12 {
      data.withUnsafeBytes { (raw: UnsafeRawBufferPointer) in
        centerR = raw.load(fromByteOffset: centerOffset, as: Float.self)
        centerG = raw.load(fromByteOffset: centerOffset + 4, as: Float.self)
        centerB = raw.load(fromByteOffset: centerOffset + 8, as: Float.self)
      }
    }
    pipelineLog.notice(
      "← Rust FFI maple_render_file_capture_f32 OK: \(buf.width)x\(buf.height) center capture RGB=(\(centerR, format: .fixed(precision: 4)), \(centerG, format: .fixed(precision: 4)), \(centerB, format: .fixed(precision: 4)))"
    )
    // Extract noise profile before defer frees the buffer (PR #1709 fix).
    let noiseProfile: [Float]? = {
      guard buf.noise_profile_len > 0, let npPtr = buf.noise_profile_data else { return nil }
      return Array(UnsafeBufferPointer(start: npPtr, count: Int(buf.noise_profile_len)))
    }()
    return MapleSceneLinearImageData(
      width: Int(buf.width),
      height: Int(buf.height),
      channels: Int(buf.channels),
      bytesPerPixel: Int(buf.bytes_per_pixel),
      pixels: data,
      noiseProfile: noiseProfile,
      iso: buf.iso,
      wbFrame: WbSliderFrame(buffer: buf, creative: CaptureCreative(capture.creative)),
      aeGain: buf.ae_gain,
      whitesAnchorEv: buf.whites_anchor_ev, nrSamplingScale: buf.nr_sampling_scale,
      nrGridOrigin: SIMD2(buf.nr_grid_origin_x, buf.nr_grid_origin_y),
      hasLensCorrections: buf.has_lens_corrections != 0,
      lensCorrectionCaInert: buf.lens_correction_ca_inert != 0,
      lensCorrectionDistortionInert: buf.lens_correction_distortion_inert != 0,
      cameraSupport: RawCameraSupport.fromFFI(buf.camera_support_json.map { UnsafePointer($0) })
    )
  }

  static func _renderSceneLinearBytes(
    ptr: UnsafePointer<UInt8>?,
    len: Int,
    hintCStr: [CChar],
    xmpCStr: UnsafePointer<CChar>?,
    quality: Quality,
    cancel: CancelFlag?
  ) throws -> MapleSceneLinearImageData {
    // Zero-filled by the imported C struct's implicit init: no frame and
    // no creative stage until the FFI writes them.
    var capture = MapleCaptureBufferF32()
    let rc = hintCStr.withUnsafeBufferPointer { hintPtr -> Int32 in
      maple_render_bytes_capture_f32(
        ptr, UInt(len), hintPtr.baseAddress,
        xmpCStr, quality.rawValue, cancel?.pointer, &capture)
    }
    return try captureImageData(
      &capture, rc: rc, base: nil, emptyMessage: "empty scene-linear buffer")
  }

  // MARK: Private helpers — scene-linear sized

  /// Within the device's refine budget the sized decode keeps its refine
  /// base (#5381), so a later capture-stage edit refines on the GPU.
  static func _renderSceneLinearSized(
    rawCStr: UnsafePointer<CChar>,
    xmpCStr: UnsafePointer<CChar>?,
    quality: Quality,
    maxLongEdge: UInt32,
    cancel: CancelFlag?
  ) throws -> MapleSceneLinearImageData {
    try renderCaptureSized(
      rawCStr: rawCStr, xmpCStr: xmpCStr, quality: quality, maxLongEdge: maxLongEdge,
      cancel: cancel)
  }

  static func _renderSceneLinearSizedBytes(
    ptr: UnsafePointer<UInt8>?,
    len: Int,
    hintCStr: [CChar],
    xmpCStr: UnsafePointer<CChar>?,
    quality: Quality,
    maxLongEdge: UInt32,
    cancel: CancelFlag?
  ) throws -> MapleSceneLinearImageData {
    try renderCaptureSized(
      ptr: ptr, len: len, hintCStr: hintCStr, xmpCStr: xmpCStr, quality: quality,
      maxLongEdge: maxLongEdge, cancel: cancel)
  }
}
