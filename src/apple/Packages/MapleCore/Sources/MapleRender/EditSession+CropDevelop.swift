// EditSession+CropDevelop.swift — how large the whole frame is developed for
// a cropped photo (#6936).
//
// The crop is cut from the whole developed frame, so a frame developed at the
// window's size leaves the kept part with only the crop's share of the pixels
// the canvas shows. The frame is developed larger instead, and
// `GpuUploadCut` uploads only the part around the crop, so a slider tick costs
// about what it does for an uncropped photo.

import CoreGraphics

extension CropImageStage {
  /// Sensors above this develop at most at half size on iOS, where a native
  /// frame of theirs would not fit beside the rest of the app. The web app
  /// has the same limit (`docs/pipeline.md`).
  nonisolated static let maxNativeDevelopPixels: CGFloat = 32_000_000

  /// The whole frame's size at which the part `crop` keeps holds a pixel for
  /// each of `target`'s, bounded by the photo's own.
  nonisolated static func developTarget(
    _ target: CGSize, crop: Crop, nativeSize native: CGSize, limitsLargeSensors: Bool
  ) -> CGSize {
    guard shouldApply(crop) else { return target }
    guard native.width > 0, native.height > 0 else {
      // Until the size is known, at most eight times the target.
      let widthShare = max(crop.right - crop.left, 1.0 / 8)
      let heightShare = max(crop.bottom - crop.top, 1.0 / 8)
      return CGSize(width: target.width / widthShare, height: target.height / heightShare)
    }
    let kept = croppedSize(crop, nativeSize: native)
    let isLarge = limitsLargeSensors && native.width * native.height > maxNativeDevelopPixels
    let scale = min(
      target.width / kept.width, target.height / kept.height, isLarge ? 0.5 : 1)
    return CGSize(width: native.width * scale, height: native.height * scale)
  }
}

@MainActor
extension EditSession {
  /// The size to develop the whole frame at so that the canvas can show
  /// `target`; `target` itself without a crop.
  func developTarget(for target: CGSize?) -> CGSize? {
    guard let target else { return nil }
    #if os(iOS)
      let limitsLargeSensors = true
    #else
      let limitsLargeSensors = false
    #endif
    return CropImageStage.developTarget(
      target, crop: effectiveCrop, nativeSize: nativeImageSize,
      limitsLargeSensors: limitsLargeSensors)
  }

  /// At fit the refine develops nothing new, except for a cropped photo whose
  /// decode leaves the kept part softer than the canvas can show it. Only
  /// where the GPU canvas draws: the CPU chain would run every slider tick
  /// over the larger frame. Deep denoise takes time with the frame's size, so
  /// it keeps the smaller one.
  func cropNeedsLargerDecode() async -> Bool {
    guard CropImageStage.shouldApply(effectiveCrop), model.deepDenoise == 0,
      GpuLiveFlag.isEnabled, gpuLiveDriver?.hasLayer == true, !gpuPresentFailed,
      ImageEditPipeline.gpuLiveSupportsSensor(
        longEdge: max(nativeImageSize.width, nativeImageSize.height)),
      let needed = CaptureRefineBudget.clampedDecodeTarget(
        model: renderModel, isRaw: asset.isRaw, target: developTarget(for: refinedTargetSize))
    else { return false }
    let snapshot = await renderActor.snapshot(forAsset: asset, liveModel: decodeKey(renderModel))
    guard snapshot.image != nil, !Self.covers(snapshot.rawResolution, needed) else { return false }
    // A file that cannot give more than it did is not asked again.
    let attempt = CropDevelopAttempt(
      decodeGeneration: snapshot.decodeGeneration, needed: needed)
    return cropDevelopAttempt != attempt
  }

  /// Notes what the larger decode delivered, so the next refine knows.
  func recordCropDevelopAttempt() async {
    guard
      let needed = CaptureRefineBudget.clampedDecodeTarget(
        model: renderModel, isRaw: asset.isRaw, target: developTarget(for: refinedTargetSize))
    else { return }
    let snapshot = await renderActor.snapshot(forAsset: asset, liveModel: decodeKey(renderModel))
    cropDevelopAttempt = CropDevelopAttempt(
      decodeGeneration: snapshot.decodeGeneration, needed: needed)
  }

  /// A decode's rows and columns can round a pixel under what was asked.
  nonisolated static func covers(_ delivered: CGSize, _ needed: CGSize) -> Bool {
    delivered.width >= needed.width * 0.99 && delivered.height >= needed.height * 0.99
  }
}

/// The decode a cropped photo's larger develop ended with, and what it was for.
struct CropDevelopAttempt: Equatable {
  let decodeGeneration: UInt64
  let needed: CGSize
}
