// GpuUploadCut.swift — which part of a cropped photo's frame the GPU canvas
// holds (#6936).
//
// Vignette, grain, tone blur and dehaze depend on where a pixel sits in the
// whole photo, or on what surrounds it, and the export renders them over the
// whole frame before it crops. The canvas therefore uploads the kept part of
// the uncropped frame plus the margin the filters read, tells the chain where
// that part sits, and shows only the kept pixels. raw-core chooses the part
// (`gpu_host::live_window`, shared with the web), so both apps cut alike.

import CoreImage
import RawPipeline

/// What decides a cut. Small and comparable: a slider tick compares it with
/// the open upload's and asks raw-core nothing.
public struct GpuCutRequest: Equatable, Sendable {
  let frameWidth: Int
  let frameHeight: Int
  /// The long edge the kept part may have on the canvas.
  let shownLongEdge: Int
  /// The most pixels the upload may hold: what the uncropped photo takes at
  /// this canvas size, the web's rule. A crop then costs no more memory, and a
  /// slider step about as long, as the whole photo does on the same device. A
  /// crop whose margin does not fit gives up some detail for it. The margin
  /// does not shrink with the canvas, so a small one may always use
  /// `smallCanvasPixels`.
  let budgetPixels: Int
  /// About what a photo takes on a phone held sideways; held upright its
  /// canvas has a third of that, and the margin would take most of it.
  private static let smallCanvasPixels = 2_000_000
  let crop: Crop
  let spatialLayers: Int
  /// Dehaze measures the haze over the whole photo.
  let wholeFrame: Bool

  /// `nil` when `crop` keeps the whole photo, which is uploaded as it is.
  init?(
    crop: Crop, decoded: CGSize, nativeSize: CGSize, targetSize: CGSize?, model: AdjustmentModel
  ) {
    guard CropImageStage.shouldApply(crop),
      let kept = CropImageStage.cropRect(crop, bufferSize: decoded, nativeSize: nativeSize),
      // The export rounds the crop to the sensor's pixels; so does this.
      let share = CropImageStage.cropRect(
        crop, bufferSize: CGSize(width: 1, height: 1), nativeSize: nativeSize)
    else { return nil }
    let target = targetSize ?? kept.size
    let scale = min(target.width / kept.width, target.height / kept.height, 1)
    frameWidth = Int(decoded.width.rounded())
    frameHeight = Int(decoded.height.rounded())
    shownLongEdge = max(1, Int((max(kept.width, kept.height) * scale).rounded()))
    let whole =
      targetSize.map {
        min(max($0.width, $0.height) / max(decoded.width, decoded.height), 1)
      } ?? 1
    budgetPixels = max(
      Self.smallCanvasPixels, Int(decoded.width * whole * decoded.height * whole))
    var rounded = crop
    rounded.left = share.minX
    rounded.right = share.maxX
    rounded.top = 1 - share.maxY
    rounded.bottom = 1 - share.minY
    rounded.angle = Self.turningTheWholePhoto(crop.angle)
    self.crop = rounded
    spatialLayers = model.localAdjustments.count { $0.adjustments.readsNeighbours }
    wholeFrame =
      Self.engaged(model.dehaze)
      || model.localAdjustments.contains { Self.engaged($0.adjustments.dehaze ?? 0) }
  }

  /// At exactly 90, 180 or 270 degrees raw-core turns the kept part, and at any
  /// other angle the whole photo. The export (`CropImageStage.apply`) always
  /// turns the whole photo, so those three go to raw-core 0.02 degrees off. The
  /// straighten slider ends at 45; only another app's sidecar holds them.
  private static func turningTheWholePhoto(_ angle: Double) -> Double {
    let quarter = (angle / 90).rounded()
    guard quarter.remainder(dividingBy: 4) != 0, abs(angle - quarter * 90) < 0.02 else {
      return angle
    }
    return quarter * 90 + 0.02
  }

  /// Whether an upload cut for this request also serves `other`.
  func covers(_ other: GpuCutRequest) -> Bool {
    frameWidth == other.frameWidth && frameHeight == other.frameHeight && crop == other.crop
      && wholeFrame == other.wholeFrame && shownLongEdge >= other.shownLongEdge
      && spatialLayers >= other.spatialLayers && budgetPixels >= other.budgetPixels
  }

  func cut() -> GpuUploadCut? {
    var request = ffi
    var window = MapleGpuLiveWindow()
    guard maple_gpu_live_window(&request, &window) == 0 else { return nil }
    return GpuUploadCut(request: self, window: window)
  }

  var ffi: MapleGpuLiveWindowRequest {
    MapleGpuLiveWindowRequest(
      native_width: UInt32(frameWidth), native_height: UInt32(frameHeight),
      shown_long_edge: UInt32(shownLongEdge), spatial_layers: UInt32(spatialLayers),
      budget_pixels: UInt64(budgetPixels),
      crop_left: Float(crop.left), crop_top: Float(crop.top), crop_right: Float(crop.right),
      crop_bottom: Float(crop.bottom), crop_angle: Float(crop.angle),
      whole_frame: wholeFrame ? 1 : 0)
  }

  /// raw-core's `needs_whole_frame` threshold.
  private static func engaged(_ value: Double) -> Bool { abs(value) >= 1e-3 }
}

/// The chosen part, in top-down pixels of the frame scaled to `frame`.
public struct GpuUploadCut: Equatable, Sendable {
  let request: GpuCutRequest
  let frame: SIMD2<Int>
  let origin: SIMD2<Int>
  let size: SIMD2<Int>
  let shown: SIMD2<Int>

  fileprivate init(request: GpuCutRequest, window w: MapleGpuLiveWindow) {
    self.request = request
    frame = SIMD2(Int(w.frame_width), Int(w.frame_height))
    origin = SIMD2(Int(w.x), Int(w.y))
    size = SIMD2(Int(w.width), Int(w.height))
    shown = SIMD2(Int(w.shown_width), Int(w.shown_height))
  }

  var ffi: MapleGpuLiveWindow {
    MapleGpuLiveWindow(
      frame_width: UInt32(frame.x), frame_height: UInt32(frame.y), x: UInt32(origin.x),
      y: UInt32(origin.y), width: UInt32(size.x), height: UInt32(size.y),
      shown_width: UInt32(shown.x), shown_height: UInt32(shown.y))
  }

  /// The part of `decoded`, the whole uncropped frame, scaled to `frame` and
  /// moved to the origin.
  func image(of decoded: CIImage) -> CIImage {
    let extent = decoded.extent
    let scaleX = CGFloat(frame.x) / extent.width
    let scaleY = CGFloat(frame.y) / extent.height
    let based = decoded.transformed(
      by: CGAffineTransform(translationX: -extent.minX, y: -extent.minY))
    let scaled =
      frame.x >= Int(extent.width.rounded())
      ? based
      : based.clampedToExtent().applyingFilter(
        "CILanczosScaleTransform",
        parameters: [kCIInputScaleKey: scaleY, kCIInputAspectRatioKey: scaleX / scaleY])
    let bottom = frame.y - origin.y - size.y
    return scaled.cropped(to: CGRect(x: origin.x, y: bottom, width: size.x, height: size.y))
      .transformed(by: CGAffineTransform(translationX: CGFloat(-origin.x), y: CGFloat(-bottom)))
  }
}

extension EditSession {
  /// The cut the canvas uploads. Sized for `model`, not `renderModel`: the
  /// saved preview renders on the same upload with the masks that are switched
  /// off, and their dehaze or sharpness needs the larger part too.
  func canvasCutRequest(crop: Crop, decoded: CGSize, targetSize: CGSize?) -> GpuCutRequest? {
    GpuCutRequest(
      crop: crop, decoded: decoded, nativeSize: nativeImageSize, targetSize: targetSize,
      model: model)
  }
}

extension PartialAdjustments {
  /// raw-core's `spatial::stencil_reach_px(..) > 0`: a control of this layer
  /// reads the pixels around the one it writes.
  fileprivate var readsNeighbours: Bool {
    [clarity, texture, sharpness, luminanceNoise, defringe].contains { ($0 ?? 0) != 0 }
  }
}

extension GpuLiveDriver {
  /// As `isOpen(coveringWidth:height:identity:)`, for a cropped photo's cut.
  func isOpen(covering request: GpuCutRequest, identity: GpuUploadIdentity) -> Bool {
    session != nil && uploadedIdentity == identity && uploadedCut?.request.covers(request) == true
  }

  /// Whether the open upload already is the one asked for.
  func isOpen(width: Int, height: Int, cut: GpuUploadCut?, identity: GpuUploadIdentity) -> Bool {
    guard let cut else { return isOpen(coveringWidth: width, height: height, identity: identity) }
    return isOpen(covering: cut.request, identity: identity)
  }
}
