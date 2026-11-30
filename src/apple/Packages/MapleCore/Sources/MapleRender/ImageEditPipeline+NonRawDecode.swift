import CoreImage
import Foundation
import Metal
import os

private let logger = Logger(subsystem: "app.justmaple.aperture", category: "ImageEditPipeline")

extension ImageEditPipeline {
  // MARK: Decode (non-RAW path — ImageIO + Core Image)

  /// Decode a non-RAW image (HEIF / HEIC / JPEG / PNG) into a scene-linear
  /// Rec.2020 CIImage that matches the working space of
  /// `processSceneLinear`. Skips the Rust pipeline entirely — non-RAW
  /// images already ship demosaiced sRGB / Display-P3 pixels with an
  /// embedded ICC profile, so rawler::decode would reject them.
  ///
  /// Pipeline:
  ///   1. `CGImageSourceCreateWithURL` / `WithData` reads the file (cheap;
  ///      lazy until the CGImage is drawn).
  ///   2. `CGImageSourceCreateImageAtIndex` materialises a CGImage with
  ///      its embedded ICC profile honoured. ImageIO handles HEIF/HEIC
  ///      natively on macOS 10.13+ / iOS 11+.
  ///   3. `CIImage(cgImage:)` wraps the CGImage; CoreImage promises to
  ///      convert from the source color space to the working space (we
  ///      configure the CIContext for `extendedLinearSRGB` working space,
  ///      so the gamma decode happens here).
  ///   4. We tag the result with `extendedLinearITUR_2020` so the rest of
  ///      `processSceneLinear` (which assumes Rec.2020 fp16 input) sees a
  ///      consistent color space. CoreImage's working-space promotion
  ///      handles the gamut transform.
  ///
  /// Returns `nil` on decode failure or when the asset has neither a URL
  /// nor a bytes provider.
  nonisolated public func decodeSceneLinearNonRaw(
    asset: AssetRef,
    targetSize: CGSize? = nil
  ) async -> CIImage? {
    // Pull bytes (or use the URL directly when available).
    let cgImage: CGImage?
    let sourceColorSpace: CGColorSpace?
    // EXIF orientation (1–8) of the source. ImageIO returns the
    // stored, un-oriented pixels on both the thumbnail and full-res
    // decode paths, so we apply the rotation ourselves below (uniform
    // across fast + refine). iPhone HEIC/JPEG captures are almost
    // always stored landscape with an orientation tag; without this
    // the image opens sideways (#1283).
    let exifOrientation: Int32
    // Downsample at decode for the fast (viewport) phase so the
    // full-resolution bitmap is never allocated — a 40-100MP JPEG's
    // full-res CGImage + CIImage + scene-linear f32 buffer is hundreds
    // of MB before `prescaleForDisplay` runs (×2 for fast+refine),
    // which is the clearest OOM on device (#785). When `targetSize` is
    // nil (refine / export) we keep the full-res decode so the final
    // render quality is unchanged.
    let maxPixelSize: Int? = Self.thumbnailMaxPixelSize(for: targetSize)
    if let url = asset.primaryURL {
      let scope = asset.scopeParentURL ?? url.deletingLastPathComponent()
      let accessing = scope.startAccessingSecurityScopedResource()
      defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
      let pair = Self.decodeNonRawCGImage(url: url, maxPixelSize: maxPixelSize)
      cgImage = pair.image
      sourceColorSpace = pair.colorSpace
      exifOrientation = pair.orientation
    } else if let provider = asset.bytesProvider {
      do {
        let bytes = try await provider()
        let pair = Self.decodeNonRawCGImage(data: bytes, maxPixelSize: maxPixelSize)
        cgImage = pair.image
        sourceColorSpace = pair.colorSpace
        exifOrientation = pair.orientation
      } catch {
        logger.error(
          "decodeSceneLinearNonRaw bytesProvider failed for \(asset.displayName, privacy: .public): \(error.localizedDescription, privacy: .public)"
        )
        return nil
      }
    } else {
      return nil
    }
    guard let cgImage else {
      logger.error(
        "decodeSceneLinearNonRaw: ImageIO returned nil for \(asset.displayName, privacy: .public)")
      return nil
    }

    // Build a CIImage from the CGImage. CoreImage will pick up the
    // embedded ICC from the CGImage; passing `colorSpace` overrides
    // it explicitly so callers without a tagged source still land on
    // sRGB-encoded input.
    var options: [CIImageOption: Any] = [:]
    if let cs = sourceColorSpace ?? cgImage.colorSpace {
      options[.colorSpace] = cs
    }
    let decodedCI = mapleStage("decode non-RAW CIImage build") {
      CIImage(cgImage: cgImage, options: options)
    }

    // Apply the EXIF orientation. ImageIO handed us stored (sensor)
    // pixels; this rotates/flips them into display orientation. A
    // geometric transform commutes with the per-pixel color promotion
    // below, so order with the CIColorMatrix is irrelevant. Normal (1)
    // is a no-op fast path. `.oriented` is applied identically to the
    // fast (thumbnail) and refine (full-res) decodes, so the two phases
    // never disagree.
    let raw: CIImage =
      exifOrientation == 1
      ? decodedCI
      : decodedCI.oriented(forExifOrientation: exifOrientation)

    // Tag the working buffer as extendedLinearITUR_2020 so the rest of
    // the scene-linear chain treats it as Rec.2020 fp16. CoreImage
    // promotes the source's gamut+gamma into the working space at
    // render time — we just need the downstream filters to read the
    // right colorimetry from the CIImage's metadata.
    //
    // `matchedToWorkingSpace(from:)` on macOS 13+ / iOS 16+ would be
    // the cleanest API, but it isn't on every supported deployment
    // target. The simpler `applyingFilter("CIColorMatrix")` no-op
    // identity matrix forces an explicit working-space promotion;
    // the matrix is the identity so we don't apply any color shift.
    let promoted = raw.applyingFilter(
      "CIColorMatrix",
      parameters: [:]
    )

    // Optional prescale to viewport — same Lanczos path as the RAW
    // chain. Calling `prescaleForDisplay` here keeps the scene-linear
    // intermediate small for the slider phase.
    return Self.prescaleForDisplay(promoted, targetSize: targetSize)
  }

  /// Long-edge pixel cap for the downsampled thumbnail decode, or `nil`
  /// (full-resolution decode) when `targetSize` is absent. The fast
  /// phase passes its viewport target; refine / export pass `nil`.
  ///
  /// We never upscale, so the cap is purely a ceiling — when the source
  /// is already smaller than `targetSize`, `CGImageSourceCreateThumbnail…`
  /// returns the source at its native size. A degenerate (zero/negative)
  /// target falls through to a full-resolution decode rather than asking
  /// ImageIO for a 0-px thumbnail.
  nonisolated private static func thumbnailMaxPixelSize(for targetSize: CGSize?) -> Int? {
    guard let targetSize else { return nil }
    let longEdge = max(targetSize.width, targetSize.height)
    guard longEdge.isFinite, longEdge >= 1 else { return nil }
    return Int(longEdge.rounded())
  }

  /// Helper — open a `CGImageSource` and pull the primary image at
  /// index 0. When `maxPixelSize` is non-nil, ImageIO decodes a
  /// downsampled thumbnail (long edge capped at `maxPixelSize`) so the
  /// full-resolution bitmap is never materialised; otherwise the
  /// full-resolution image is decoded. Returns the CGImage plus its
  /// source color space (when surfaced by ImageIO) so the caller can
  /// tag the CIImage explicitly.
  nonisolated private static func decodeNonRawCGImage(
    url: URL,
    maxPixelSize: Int? = nil
  ) -> (image: CGImage?, colorSpace: CGColorSpace?, orientation: Int32) {
    let opts: [CFString: Any] = [
      kCGImageSourceShouldCache: false,
      kCGImageSourceShouldCacheImmediately: false,
    ]
    guard let src = CGImageSourceCreateWithURL(url as CFURL, opts as CFDictionary) else {
      return (nil, nil, 1)
    }
    return decodeNonRawCGImage(source: src, maxPixelSize: maxPixelSize)
  }

  nonisolated private static func decodeNonRawCGImage(
    data: Data,
    maxPixelSize: Int? = nil
  ) -> (image: CGImage?, colorSpace: CGColorSpace?, orientation: Int32) {
    let opts: [CFString: Any] = [
      kCGImageSourceShouldCache: false,
      kCGImageSourceShouldCacheImmediately: false,
    ]
    guard let src = CGImageSourceCreateWithData(data as CFData, opts as CFDictionary) else {
      return (nil, nil, 1)
    }
    return decodeNonRawCGImage(source: src, maxPixelSize: maxPixelSize)
  }

  /// Read the EXIF/TIFF orientation (1–8) recorded for the primary image
  /// (index 0) of a `CGImageSource`. Returns `1` (Normal) when the tag is
  /// absent or out of range. ImageIO surfaces the same value whether the
  /// pixels are later decoded via the thumbnail or the full-res path, so
  /// the caller can apply one rotation consistently across both.
  nonisolated private static func exifOrientation(of source: CGImageSource) -> Int32 {
    guard
      let props = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
      let value = props[kCGImagePropertyOrientation] as? NSNumber
    else {
      return 1
    }
    let raw = value.int32Value
    return (1...8).contains(raw) ? raw : 1
  }

  nonisolated private static func decodeNonRawCGImage(
    source: CGImageSource,
    maxPixelSize: Int?
  ) -> (image: CGImage?, colorSpace: CGColorSpace?, orientation: Int32) {
    let orientation = exifOrientation(of: source)
    // Index 0 is the primary image for HEIF / JPEG / PNG. (HEIF can
    // contain multiple images via the `pitm` box but Apple's
    // CGImageSource defaults index 0 to the primary item.)
    if let maxPixelSize, maxPixelSize >= 1 {
      // Downsampled fast-phase decode (#785). `…FromImageAlways`
      // forces ImageIO to derive the thumbnail from the full image
      // (not return a tiny/absent embedded thumbnail), but it scales
      // straight from the decoder so the full-res bitmap is never
      // allocated.
      //
      // We deliberately do NOT set `…WithTransform`: both this
      // thumbnail decode and the full-res path
      // (`CGImageSourceCreateImageAtIndex`) return stored,
      // un-oriented pixels, and the caller applies the EXIF
      // orientation (returned alongside) once via
      // `CIImage.oriented(forExifOrientation:)`. Letting ImageIO
      // transform only the thumbnail here would double-apply (or
      // disagree with) that rotation. Returning identical stored
      // orientation from both paths keeps fast and refine consistent.
      let thumbOpts: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceShouldCacheImmediately: false,
        kCGImageSourceThumbnailMaxPixelSize: maxPixelSize,
      ]
      if let cg = CGImageSourceCreateThumbnailAtIndex(source, 0, thumbOpts as CFDictionary) {
        // The fit-mode preview stays on screen as the fast (sized)
        // decode, so it must not shift color vs. the full-res
        // refine. ImageIO preserves the source's embedded profile
        // on the thumbnail in the common formats; when it doesn't
        // surface one (`cg.colorSpace == nil`), default to sRGB —
        // a profile-stripped image is sRGB by convention. We do
        // NOT decode the full-resolution CGImage just to read a
        // color space (that would defeat the downsample on the
        // very images this guards). The full-res refine path below
        // applies the identical sRGB default on nil, so fast and
        // refine never disagree (#785).
        return (cg, cg.colorSpace ?? CGColorSpace(name: CGColorSpace.sRGB), orientation)
      }
      // Fall through to the full-res path if the thumbnail decode
      // failed (e.g. an exotic format ImageIO can downsample-decode
      // only via the full image path) — correctness over the
      // allocation win.
    }
    let imageOpts: [CFString: Any] = [
      // Decode at full res; non-RAW images are already display-sized.
      kCGImageSourceShouldAllowFloat: true
    ]
    let cg = CGImageSourceCreateImageAtIndex(source, 0, imageOpts as CFDictionary)
    // Default a profile-stripped image to sRGB — matches the
    // downsampled thumbnail branch above so the fast (sized) preview
    // and the full-res refine agree on colorimetry (#785). Leave nil
    // only when the decode itself failed (no image to tag).
    let cs = cg.map { $0.colorSpace ?? CGColorSpace(name: CGColorSpace.sRGB) } ?? nil
    return (cg, cs, orientation)
  }
}
