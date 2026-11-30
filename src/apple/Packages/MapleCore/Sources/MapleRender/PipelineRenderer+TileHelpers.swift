import Foundation
import OSLog
import RawPipeline

extension PipelineRenderer {
  // MARK: Tile private helpers

  static func _openRawHandle(
    rawCStr: UnsafePointer<CChar>,
    xmpCStr: UnsafePointer<CChar>?
  ) throws -> MapleRawHandle {
    var handlePtr: UnsafeMutablePointer<RawPipeline.MapleRawHandle>? = nil
    let rc = maple_open_raw_handle(rawCStr, xmpCStr, &handlePtr)
    guard rc == 0, let p = handlePtr else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    return MapleRawHandle(pointer: p)
  }

  static func _openRawHandleBytes(
    ptr: UnsafePointer<UInt8>?,
    len: Int,
    hintCStr: [CChar],
    xmpCStr: UnsafePointer<CChar>?
  ) throws -> MapleRawHandle {
    var handlePtr: UnsafeMutablePointer<RawPipeline.MapleRawHandle>? = nil
    let rc = hintCStr.withUnsafeBufferPointer { hintPtr -> Int32 in
      maple_open_raw_handle_bytes(
        ptr, UInt(len), hintPtr.baseAddress,
        xmpCStr, &handlePtr
      )
    }
    guard rc == 0, let p = handlePtr else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    return MapleRawHandle(pointer: p)
  }

  static func _renderFileTile(
    rawCStr: UnsafePointer<CChar>,
    xmpCStr: UnsafePointer<CChar>?,
    srcX: UInt32, srcY: UInt32, srcW: UInt32, srcH: UInt32,
    outW: UInt32, outH: UInt32,
    quality: Quality,
    decodedTemperature: Double? = nil,
    decodedTint: Double? = nil
  ) throws -> MapleSceneLinearImageData {
    var buf = MapleSceneLinearBuffer(
      fp16_rgba: nil, len_bytes: 0, channels: 0,
      bytes_per_pixel: 0, width: 0, height: 0
    )
    let rc = maple_render_file_scene_linear_tile(
      rawCStr, xmpCStr,
      srcX, srcY, srcW, srcH,
      outW, outH,
      quality.rawValue,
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

  static func _renderBytesTile(
    ptr: UnsafePointer<UInt8>?,
    len: Int,
    hintCStr: [CChar],
    xmpCStr: UnsafePointer<CChar>?,
    srcX: UInt32, srcY: UInt32, srcW: UInt32, srcH: UInt32,
    outW: UInt32, outH: UInt32,
    quality: Quality,
    decodedTemperature: Double? = nil,
    decodedTint: Double? = nil
  ) throws -> MapleSceneLinearImageData {
    var buf = MapleSceneLinearBuffer(
      fp16_rgba: nil, len_bytes: 0, channels: 0,
      bytes_per_pixel: 0, width: 0, height: 0
    )
    let rc = hintCStr.withUnsafeBufferPointer { hintPtr -> Int32 in
      maple_render_bytes_scene_linear_tile(
        ptr, UInt(len), hintPtr.baseAddress,
        xmpCStr,
        srcX, srcY, srcW, srcH,
        outW, outH,
        quality.rawValue,
        Float(decodedTemperature ?? 0.0),
        Float(decodedTint ?? 0.0),
        &buf
      )
    }
    guard rc == 0 else {
      let msg = maple_last_error().map { String(cString: $0) } ?? "unknown error"
      throw PipelineError.renderFailed(code: Int(rc), message: msg)
    }
    defer { maple_free_scene_linear_buffer(&buf) }
    guard buf.len_bytes > 0, let bufPtr = buf.fp16_rgba else {
      throw PipelineError.renderFailed(code: Int(rc), message: "empty tile buffer")
    }
    let data = mapleStage("decode result copy") {
      Data(bytes: bufPtr, count: Int(buf.len_bytes))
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
}
