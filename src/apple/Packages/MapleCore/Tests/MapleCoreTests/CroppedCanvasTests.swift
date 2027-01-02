// CroppedCanvasTests.swift — how large a cropped photo is developed, and which
// part of it the GPU canvas uploads (#6936).

import CoreImage
import XCTest

@testable import MapleEditModel
@testable import MapleRender

final class CroppedCanvasTests: XCTestCase {
  private let native = CGSize(width: 6000, height: 4000)
  private let canvas = CGSize(width: 2400, height: 1600)

  private func kept(_ share: Double, angle: Double = 0) -> Crop {
    let edge = (1 - share) / 2
    return Crop(top: edge, left: edge, bottom: 1 - edge, right: 1 - edge, angle: angle)
  }

  private func develop(_ crop: Crop, large: Bool = false) -> CGSize {
    CropImageStage.developTarget(
      canvas, crop: crop, nativeSize: native, limitsLargeSensors: large)
  }

  private func request(
    _ crop: Crop, target: CGSize? = nil, set: (inout AdjustmentModel) -> Void = { _ in }
  ) throws -> GpuCutRequest {
    var model = AdjustmentModel()
    model.crop = crop
    set(&model)
    return try XCTUnwrap(
      GpuCutRequest(
        crop: crop, decoded: native, nativeSize: native, targetSize: target ?? canvas,
        model: model))
  }

  func testACropIsDevelopedLargeEnoughToFillTheCanvas() {
    XCTAssertEqual(develop(.identity), canvas)
    XCTAssertEqual(develop(kept(0.5)).width, 4800, accuracy: 4)
    XCTAssertEqual(develop(kept(0.2)), native, "never more than the photo has")
  }

  func testALargeSensorIsDevelopedAtHalfSizeWhereMemoryIsShort() {
    let target = { (large: Bool) in
      CropImageStage.developTarget(
        self.canvas, crop: self.kept(0.2), nativeSize: CGSize(width: 9000, height: 6000),
        limitsLargeSensors: large)
    }
    XCTAssertEqual(target(false).width, 9000, accuracy: 1)
    XCTAssertEqual(target(true).width, 4500, accuracy: 1)
    XCTAssertEqual(develop(kept(0.2), large: true), native, "24 MP is not large")
  }

  func testAnUncroppedPhotoIsUploadedWhole() {
    XCTAssertNil(
      GpuCutRequest(
        crop: .identity, decoded: native, nativeSize: native, targetSize: canvas,
        model: AdjustmentModel()))
  }

  func testAnUploadHoldsNoMoreThanTheUncroppedPhoto() throws {
    for crop in [kept(0.7), kept(0.4), kept(0.2), kept(0.7, angle: 5)] {
      let cut = try XCTUnwrap(try request(crop).cut())
      XCTAssertLessThanOrEqual(cut.size.x * cut.size.y, 2400 * 1600)
      XCTAssertLessThanOrEqual(cut.shown.x, 2400)
      // The crop's own share of a frame at the canvas's size.
      XCTAssertGreaterThan(Double(cut.shown.x), 2400 * (crop.right - crop.left) * 1.05)
    }
  }

  func testDehazeUploadsTheWholeFrame() throws {
    let cut = try XCTUnwrap(try request(kept(0.4)) { $0.dehaze = 40 }.cut())
    XCTAssertEqual(cut.origin, .zero)
    XCTAssertEqual(cut.size, cut.frame)
  }

  func testAnOpenUploadServesASliderStepButNotAnotherCrop() throws {
    let open = try request(kept(0.4))
    XCTAssertTrue(open.covers(try request(kept(0.4)) { $0.exposure = 1 }))
    XCTAssertTrue(open.covers(try request(kept(0.4), target: CGSize(width: 1200, height: 800))))
    XCTAssertFalse(open.covers(try request(kept(0.5))))
    XCTAssertFalse(open.covers(try request(kept(0.4)) { $0.dehaze = 40 }))
    XCTAssertFalse(
      try request(kept(0.4), target: CGSize(width: 1200, height: 800)).covers(open))
  }

  /// The saved preview renders on the canvas's upload with every mask, also
  /// one that is switched off on the canvas.
  @MainActor
  func testTheUploadAlsoServesAMaskThatIsSwitchedOff() throws {
    let mask = LocalAdjustment(
      mask: .radial(
        center: MaskPoint(x: 0.5, y: 0.5), radii: MaskPoint(x: 0.2, y: 0.2),
        angle: 0, feather: 0.5, invert: false),
      adjustments: PartialAdjustments(dehaze: 40))
    let session = EditSession.preview()
    session.nativeImageSize = native
    session.model.localAdjustments = [mask]
    session.setMaskEnabled(id: mask.id, enabled: false)
    let request = try XCTUnwrap(
      session.canvasCutRequest(crop: kept(0.4), decoded: native, targetSize: canvas))
    XCTAssertTrue(request.wholeFrame)
  }

  /// The export turns the whole photo about its centre and then cuts the
  /// crop, at a quarter turn from another app's sidecar too.
  func testAQuarterTurnKeepsTheExportsShapeAndPlace() throws {
    for angle in [90.0, 180, 270, -90] {
      let cut = try XCTUnwrap(try request(kept(0.4, angle: angle)).cut())
      XCTAssertEqual(Double(cut.shown.x) / Double(cut.shown.y), 1.5, accuracy: 0.01, "\(angle)")
    }
    let corner = Crop(top: 0.1, left: 0.1, bottom: 0.4, right: 0.4, angle: 180)
    let cut = try XCTUnwrap(try request(corner).cut())
    XCTAssertGreaterThan(cut.origin.x + cut.size.x / 2, cut.frame.x / 2)
    XCTAssertGreaterThan(cut.origin.y + cut.size.y / 2, cut.frame.y / 2)
  }

  func testTheUploadIsThatPartOfThePhoto() throws {
    let cut = try XCTUnwrap(try request(kept(0.2)).cut())
    XCTAssertEqual(cut.frame, SIMD2(6000, 4000))
    // Red left of the crop's middle, green right of it.
    let frame = CIImage(color: CIColor(red: 0, green: 1, blue: 0))
      .cropped(to: CGRect(origin: .zero, size: native))
    let left = CIImage(color: CIColor(red: 1, green: 0, blue: 0))
      .cropped(to: CGRect(x: 0, y: 0, width: 3000, height: 4000))
    let image = cut.image(of: left.composited(over: frame))
    XCTAssertEqual(
      image.extent, CGRect(x: 0, y: 0, width: cut.size.x, height: cut.size.y))
    var pixel = [UInt8](repeating: 0, count: 8)
    CIContext(options: [.workingColorSpace: NSNull()]).render(
      image, toBitmap: &pixel, rowBytes: 8,
      bounds: CGRect(x: 2999 - cut.origin.x, y: 100, width: 2, height: 1), format: .RGBA8,
      colorSpace: nil)
    XCTAssertEqual(Array(pixel), [255, 0, 0, 255, 0, 255, 0, 255])
  }
}
