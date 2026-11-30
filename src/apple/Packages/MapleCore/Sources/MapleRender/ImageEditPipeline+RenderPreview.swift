import CoreImage
import Foundation
import Metal
import os

extension ImageEditPipeline {
  // MARK: Render preview (processed CIImage → CGImage)

  /// Materialise a processed CIImage into a CGImage at (at most) the given
  /// target size. Used by the on-demand export path and by diagnostic
  /// tools; the live slider path currently publishes CIImage directly
  /// (see `EditSession.renderedPreview`) and lets SwiftUI's `CIImageView`
  /// handle the final raster.
  ///
  /// Target-size math matches the reference — never upscale, use
  /// Lanczos-style downscale via a lazy transform so the CoreImage render
  /// planner can fuse it with the filter chain and auto-tile.
  nonisolated public func renderPreview(_ ciImage: CIImage, targetSize: CGSize) -> CGImage? {
    let extent = ciImage.extent
    guard extent.width > 0, extent.height > 0 else { return nil }

    let sx = targetSize.width / extent.width
    let sy = targetSize.height / extent.height
    let scale = min(sx, sy, 1.0)

    let scaled: CIImage =
      scale < 1.0
      ? ciImage.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
      : ciImage

    return context.createCGImage(scaled, from: scaled.extent)
  }

  // MARK: Materialise a region (visible-rect refine)

  /// Force CoreImage to materialise `image` over the given `rect` into
  /// a CGImage using the pipeline's Metal-backed context. Equivalent
  /// to `CIContext.createCGImage(image, from: rect, format:colorSpace:)`,
  /// exposed so EditSession's visible-region refine path can reuse the
  /// shared context (avoids spinning up a sibling Metal command queue
  /// per slider tick).
  ///
  /// Output format is `RGBAf`, tagged `colorSpace` — **must match** the
  /// primaries `image`'s bytes are actually gamma-encoded in, or this is a
  /// silent mistag, not a real conversion. `processSceneLinear`'s output
  /// is `encodeDisplayViaFFI`'s result (#877, P3-aware since #3190):
  /// encoded in `DisplayEncodePlan.resolve`'s target — Display P3 when the
  /// canvas is P3 (Auto included since #4741) and no film cube follows,
  /// sRGB otherwise. Callers pass that plan's `colorSpace` here (jules
  /// review on #3239: this used to be hardcoded to
  /// `displayEncodedColorSpace`/sRGB regardless of what `image` actually
  /// carried, causing an unintended P3→sRGB conversion at materialization
  /// whenever the canvas was P3). Defaults to `displayEncodedColorSpace`
  /// so a caller that hasn't been updated for #3190 keeps its prior,
  /// still-correct-for-sRGB-canvas behavior. Materialising in the SAME
  /// space `image` is tagged keeps this path byte-consistent with the
  /// live `CIImageView` path: both hand CoreImage an already-in-gamut
  /// image and let it convert (a no-op when the tag already matches the
  /// canvas) rather than clamp. (Pre-#877 this materialised to
  /// extended-linear Rec.2020 because the chain output was still
  /// display-linear Rec.2020 and CoreImage did the Rec.2020→sRGB
  /// per-channel-clamp encode at `createCGImage` — that clamp was the
  /// wide-gamut-green blowout the encode now fixes upstream.)
  nonisolated public func materializeRegion(
    _ image: CIImage,
    rect: CGRect,
    colorSpace: CGColorSpace = ImageEditPipeline.displayEncodedColorSpace
  ) -> CGImage? {
    return context.createCGImage(image, from: rect, format: .RGBAf, colorSpace: colorSpace)
  }

  // MARK: Prescale helper (tiling-friendly)

  /// Lanczos-downscale `input` to fit within `targetSize` (aspect
  /// preserved). Never upscales; returns `input` unchanged when the ratio
  /// would be ≥ 0.99. Ported from Maple reference — the CIImage returned
  /// is lazy, so the downscale and the filter chain fuse into a single
  /// render plan and the full-res intermediate never materialises.
  // `internal` (not `private`) so the gpu-gated `ImageEditPipeline+GpuLive`
  // extension can compute the same post-prescale extent the GPU upload uses.
  nonisolated static func prescaleForDisplay(
    _ input: CIImage,
    targetSize: CGSize?
  ) -> CIImage {
    guard let targetSize else { return input }
    let extent = input.extent
    guard extent.width > 0, extent.height > 0 else { return input }
    let sx = targetSize.width / extent.width
    let sy = targetSize.height / extent.height
    let scale = min(sx, sy, 1.0)
    guard scale < 0.99 else { return input }

    let clamped = input.clampedToExtent()
    let lanczos = clamped.applyingFilter(
      "CILanczosScaleTransform",
      parameters: [
        kCIInputScaleKey: scale,
        kCIInputAspectRatioKey: 1.0,
      ])
    return lanczos.cropped(
      to: CGRect(
        x: 0, y: 0,
        width: floor(extent.width * scale),
        height: floor(extent.height * scale)
      ))
  }

  // MARK: Private helpers

  nonisolated func ciImage(from data: MapleImageData, phase: RenderPhase) -> CIImage? {
    guard data.pixels.count == data.width * data.height * 3 else { return nil }
    let w = data.width
    let h = data.height

    // Build a CIImage from the packed sRGB u8 buffer.
    let bitmapInfo = CGImageAlphaInfo.none.rawValue
    // Copy the pixel bytes so the data provider doesn't outlive `data`.
    let copy = data.pixels
    let dp = CGDataProvider(data: copy as CFData)!

    let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)!
    let cgImgOpt: CGImage? = mapleStage("decode CIImage build") {
      CGImage(
        width: w, height: h,
        bitsPerComponent: 8, bitsPerPixel: 24,
        bytesPerRow: w * 3,
        space: colorSpace,
        bitmapInfo: CGBitmapInfo(rawValue: bitmapInfo),
        provider: dp,
        decode: nil,
        shouldInterpolate: true,
        intent: .defaultIntent
      )
    }
    guard let cgImg = cgImgOpt else { return nil }

    var ci = CIImage(cgImage: cgImg)

    if phase == .fast {
      // Downscale to ≤ 2MP for fast phase.
      let maxPixels: Int = 2_000_000
      let pixels = w * h
      if pixels > maxPixels {
        let scale = sqrt(Double(maxPixels) / Double(pixels))
        ci = ci.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
      }
    }
    return ci
  }
}
