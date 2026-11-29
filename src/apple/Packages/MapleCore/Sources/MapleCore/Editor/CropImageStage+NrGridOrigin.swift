// CropImageStage+NrGridOrigin.swift — #6246.

import CoreGraphics

extension CropImageStage {
  /// The chroma NR grid origin of `crop`'s cut-out of a developed buffer of
  /// `bufferSize` whose own grid origin is `frameOrigin`: the frame's origin
  /// plus the cut-out's top-left in top-down pixels, so a native-density live
  /// pass on the cut-out denoises on the export's grid. A straightened crop
  /// resamples the frame, so no grid of it lines up with the export's; it
  /// keeps the frame's origin.
  nonisolated static func nrGridOrigin(
    frameOrigin: SIMD2<Int32>, crop: Crop, bufferSize: CGSize, nativeSize: CGSize
  ) -> SIMD2<Int32> {
    guard shouldApply(crop), crop.angle == 0,
      let rect = cropRect(crop, bufferSize: bufferSize, nativeSize: nativeSize)
    else { return frameOrigin }
    let left = Int32(rect.minX.rounded())
    let top = Int32((bufferSize.height - rect.maxY).rounded())
    return frameOrigin &+ SIMD2(left, top)
  }
}
