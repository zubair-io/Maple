// PipelineRenderer.swift — Swift-safe wrapper around the raw-ffi C API.
//
// FFI surface (from RawPipeline.xcframework / raw-ffi/src/lib.rs):
//
//   int32_t maple_render_file(const char* raw_path,
//                             const char* xmp_path,   // nullable
//                             MapleImageBuffer* out);
//   int32_t maple_render_bytes(const uint8_t* raw,
//                              uintptr_t len,
//                              const char* hint_ext,  // e.g. "dng"
//                              const char* xmp_path,  // nullable
//                              MapleImageBuffer* out);
//   void    maple_free_buffer(MapleImageBuffer* buffer);
//   const char* maple_last_error(void);               // thread-local
//
// Swift design:
//   - `MapleImageData` is a value type (struct) that copies pixel bytes out of
//     the C buffer, so no unsafe lifetime management leaks into callers.
//   - `PipelineRenderer` is a Sendable struct; all mutable state lives in the
//     C library's thread-local error slot.

import Foundation
import OSLog
import RawPipeline

private let pipelineLog = Logger(subsystem: "app.justmaple.aperture", category: "PipelineRenderer")

// MARK: - MapleImageData

/// Pixel buffer returned by PipelineRenderer. Owns its byte storage.
/// Pixels are packed sRGB u8, row-major, 3 bytes per pixel (R G B).
public struct MapleImageData: Sendable {
  public let width: Int
  public let height: Int
  /// Raw sRGB bytes, length == 3 * width * height
  public let pixels: Data

  public var pixelCount: Int { width * height }

  // Convenience: retrieve a single pixel (0-indexed, no bounds check in release).
  @inlinable
  public func rgb(x: Int, y: Int) -> (UInt8, UInt8, UInt8) {
    let base = (y * width + x) * 3
    return (pixels[base], pixels[base + 1], pixels[base + 2])
  }
}

// MARK: - PipelineRenderer

/// Thread-safe renderer around the Rust `raw-ffi` staticlib.
///
/// Usage:
/// ```swift
/// let image = try PipelineRenderer.render(rawPath: url, xmpPath: sidecarURL)
/// ```
public struct PipelineRenderer: Sendable {
  // No stored properties; the FFI has no object state.
  public init() {}

  /// Return code the Rust scene-linear f32 FFI entries use for a render the
  /// host cancelled mid-flight (#951 — `RC_CANCELLED` in
  /// `raw-ffi/src/scene_linear_f32.rs`). Mapped to `PipelineError.cancelled`
  /// so the caller can drop the result on the silent stale path instead of
  /// surfacing a render error. Must stay in lockstep with the Rust constant.
  static let rcCancelled: Int32 = 4

  /// Render a RAW file with optional XMP sidecar.
  ///
  /// - Parameters:
  ///   - rawPath: URL to the RAW/DNG file.
  ///   - xmpPath: Optional URL to the XMP sidecar. Pass `nil` to use
  ///              `AdjustmentModel::default()`.
  /// - Returns: The rendered `MapleImageData`.
  /// - Throws: `PipelineError` if the Rust side returns a non-zero status.
  /// Render quality knob. `preview` takes the half-resolution path through
  /// the Rust pipeline (quad demosaic + 4× fewer pixels through every
  /// downstream stage) so a 100 MP RAW lands in a few seconds instead of
  /// minutes. `full` uses bilinear demosaic (legacy value, preserved for ABI
  /// compatibility). `amaze` uses the AMaZE demosaic for highest quality on
  /// Bayer images — this is the export/refine path (#940).
  public enum Quality: Int32 {
    case full = 0
    case preview = 1
    case amaze = 2
  }

  public static func render(
    rawPath: URL,
    xmpPath: URL? = nil,
    quality: Quality = .full
  ) throws -> MapleImageData {
    try rawPath.withPathCString { rawCStr in
      if let xmpPath {
        return try xmpPath.withPathCString { xmpCStr in
          try _render(rawCStr: rawCStr, xmpCStr: xmpCStr, quality: quality)
        }
      } else {
        return try _render(rawCStr: rawCStr, xmpCStr: nil, quality: quality)
      }
    }
  }

  /// Render a RAW+XMP to an sRGB 8-bit RGB buffer, blending a film-look
  /// lattice into the render (epic #2683, Task 10) — the `maple_render_file`
  /// sibling `maple_render_file_with_film` wraps. `filmLut` is the flat
  /// `size³·3` grid `FilmLutStore.lattice(for:)` decodes (layout
  /// `((b*N+g)*N+r)*3+c`, matching `maple_film_lut_decode`'s output); `nil`
  /// renders WITHOUT a look, byte-identical to `render(rawPath:xmpPath:quality:)`.
  ///
  /// `xmpPath` MUST reflect the caller's live adjustments — this entry
  /// reads the sidecar off DISK (unlike the CPU per-tick chain, which
  /// takes the in-memory `AdjustmentModel` directly), so a caller with a
  /// debounced pending sidecar write must flush it first
  /// (`EditSession.flushPendingSidecarWrite()`) or the render reflects a
  /// stale model.
  public static func render(
    rawPath: URL,
    xmpPath: URL? = nil,
    quality: Quality = .full,
    filmLut: (data: [Float], size: Int, key: UInt32)?
  ) throws -> MapleImageData {
    try rawPath.withPathCString { rawCStr in
      if let xmpPath {
        return try xmpPath.withPathCString { xmpCStr in
          try _renderWithFilm(
            rawCStr: rawCStr, xmpCStr: xmpCStr, quality: quality, filmLut: filmLut)
        }
      } else {
        return try _renderWithFilm(
          rawCStr: rawCStr, xmpCStr: nil, quality: quality, filmLut: filmLut)
      }
    }
  }

  /// Render a RAW from an in-memory byte buffer. Required for sources that
  /// don't expose a filesystem URL (PhotoKit, self-hosted API).
  ///
  /// - Parameters:
  ///   - rawBytes: Full RAW file bytes. Ownership stays with the caller;
  ///               the bytes are copied into Rust's decoder via a borrowed
  ///               pointer.
  ///   - hint:     RAW extension hint *without* the leading dot (e.g.
  ///               `"dng"`, `"cr2"`, `"arw"`). Empty string is allowed — the
  ///               decoder will fall through to content sniffing.
  ///   - xmpPath:  Optional URL to an XMP sidecar on disk. `nil` uses
  ///               `AdjustmentModel::default()`.
  public static func render(
    rawBytes: Data,
    hint: String,
    xmpPath: URL? = nil,
    quality: Quality = .full
  ) throws -> MapleImageData {
    guard let hintCStr = hint.cString(using: .utf8) else {
      throw PipelineError.hintEncodingError(hint)
    }
    return try rawBytes.withUnsafeBytes { (buf: UnsafeRawBufferPointer) in
      let base = buf.baseAddress?.assumingMemoryBound(to: UInt8.self)
      if let xmpPath {
        return try xmpPath.withPathCString { xmpCStr in
          try _renderBytes(
            ptr: base, len: buf.count,
            hintCStr: hintCStr,
            xmpCStr: xmpCStr,
            quality: quality
          )
        }
      } else {
        return try _renderBytes(
          ptr: base, len: buf.count,
          hintCStr: hintCStr,
          xmpCStr: nil,
          quality: quality
        )
      }
    }
  }
}

// MARK: - MapleRawHandle (Swift wrapper around the opaque C handle)

/// Sendable wrapper for the opaque `*mut MapleRawHandle` returned by
/// `maple_open_raw_handle`. Owns the underlying C-allocated state and
/// frees it via `maple_close_raw_handle` exactly once when the last
/// reference drops. `@unchecked Sendable` because the underlying
/// pointer is opaque from Swift's perspective and the caller (typically
/// `RawImageCache` — Plan 3 Task 5) is responsible for serializing
/// access through an actor.
///
/// The Rust side guarantees thread safety for `maple_render_handle_*`
/// calls against a single handle: each call snapshots the inner
/// `RawImage` + `AdjustmentModel` references and runs the development
/// chain on a dedicated worker thread (16 MB stack via
/// `with_large_stack`). The handle's pointee is never mutated after
/// `maple_open_raw_handle` returns, so concurrent reads from multiple
/// threads are safe.
///
/// Cross-link: .archived-plans/plans/2026-04-25-deep-zoom-tile-rendering.md
/// Task 4. The C ABI is in
/// src/apple/Frameworks/RawPipeline.xcframework/.../Headers/RawPipeline.h.
public final class MapleRawHandle: @unchecked Sendable {
  /// Pointer to the C-side `MapleRawHandle` struct. Not introspected
  /// from Swift; use the FFI entries to operate on it.
  let pointer: UnsafeMutablePointer<RawPipeline.MapleRawHandle>

  init(pointer: UnsafeMutablePointer<RawPipeline.MapleRawHandle>) {
    self.pointer = pointer
  }

  deinit {
    // SAFETY: `pointer` came from `maple_open_raw_handle` (or its
    // bytes variant). `maple_close_raw_handle` is a no-op for null
    // pointers and frees the inner allocation exactly once.
    maple_close_raw_handle(pointer)
  }
}

// MARK: - PipelineError

public enum PipelineError: Error, LocalizedError {
  case renderFailed(code: Int, message: String)
  case pathEncodingError(URL)
  case hintEncodingError(String)
  /// The asset exposes neither a `primaryURL` nor a `bytesProvider`, so
  /// there is nothing to decode. Thrown by the local-histogram path for a
  /// degenerate `AssetRef`; callers fall back to the placeholder.
  case noByteSource
  /// The render was cancelled by the host (#951) — a newer decode superseded
  /// this one (asset switch / profile toggle / invalidate). Not a failure;
  /// callers map it onto the silent "dropped" path (the same place the
  /// generation guard drops stale results), not the error path.
  case cancelled

  public var errorDescription: String? {
    switch self {
    case .renderFailed(let code, let message):
      return "Pipeline render failed (code \(code)): \(message)"
    case .pathEncodingError(let url):
      return "Path cannot be encoded as UTF-8: \(url.path)"
    case .hintEncodingError(let s):
      return "Decoder hint cannot be encoded as UTF-8: \(s)"
    case .noByteSource:
      return "Asset has no file URL or bytes provider."
    case .cancelled:
      return "Render cancelled."
    }
  }
}

// MARK: - URL + path C string helper

extension URL {
  /// Call `body` with a temporary UTF-8 C string of `path`.
  func withPathCString<R>(_ body: (UnsafePointer<CChar>) throws -> R) throws -> R {
    let p = self.path
    guard let cstr = p.cString(using: .utf8) else {
      throw PipelineError.pathEncodingError(self)
    }
    return try cstr.withUnsafeBufferPointer { ptr in
      try body(ptr.baseAddress!)
    }
  }
}
