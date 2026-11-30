// CropNrGridOriginTests.swift — #6246: the GPU-live upload of a crop
// denoises chroma on the export's 2×2 grid only if it carries the crop's
// top-left, in top-down native pixels, on top of the frame's own origin.

import CoreGraphics
import XCTest

@testable import MapleCore
@testable import MapleRender

final class CropNrGridOriginTests: XCTestCase {
  private let native = CGSize(width: 101, height: 81)

  private func origin(_ crop: Crop, frame: SIMD2<Int32> = .zero) -> SIMD2<Int32> {
    CropImageStage.nrGridOrigin(
      frameOrigin: frame, crop: crop, bufferSize: native, nativeSize: native)
  }

  func testAnUnstraightenedCropAddsItsTopLeftInTopDownPixels() {
    let crop = Crop(top: 5.0 / 81, left: 7.0 / 101, bottom: 70.0 / 81, right: 90.0 / 101, angle: 0)
    XCTAssertEqual(origin(crop), SIMD2(7, 5))
    XCTAssertEqual(origin(crop, frame: SIMD2(1, 0)), SIMD2(8, 5))
  }

  func testTheTopLeftIsTheCroppedImagesFirstPixel() throws {
    let crop = Crop(top: 6.0 / 81, left: 3.0 / 101, bottom: 1, right: 1, angle: 0)
    let rect = try XCTUnwrap(
      CropImageStage.cropRect(crop, bufferSize: native, nativeSize: native))
    XCTAssertEqual(rect.minX, 3)
    XCTAssertEqual(native.height - rect.maxY, 6)
    XCTAssertEqual(origin(crop), SIMD2(3, 6))
  }

  func testAStraightenedCropKeepsTheFrameOrigin() {
    let crop = Crop(top: 5.0 / 81, left: 7.0 / 101, bottom: 1, right: 1, angle: 2.5)
    XCTAssertEqual(origin(crop, frame: SIMD2(1, 1)), SIMD2(1, 1))
  }

  func testNoCropKeepsTheFrameOrigin() {
    XCTAssertEqual(origin(.identity, frame: SIMD2(0, 1)), SIMD2(0, 1))
  }

  func testBothRenderParamsCarryTheOrigin() {
    let cpu = PipelineRenderer.makeParams(from: .default, nrGridOrigin: SIMD2(3, -2))
    XCTAssertEqual(SIMD2(cpu.nr_grid_origin_x, cpu.nr_grid_origin_y), SIMD2(3, -2))
    let gpu = PipelineRenderer.makeGpuLiveParams(from: .default, nrGridOrigin: SIMD2(1, 4))
    XCTAssertEqual(SIMD2(gpu.nr_grid_origin_x, gpu.nr_grid_origin_y), SIMD2(1, 4))
  }

  func testAnUploadOnAnotherGridReopensTheSession() async throws {
    let session = try GpuLiveSession(
      pixels: [Float](repeating: 0.18, count: 8 * 8 * 4), width: 8, height: 8,
      nrGridOrigin: SIMD2(1, 0))
    let exports = { (origin: SIMD2<Int32>) in
      GpuUploadExports(
        noiseProfile: nil, iso: 0, whitesAnchorEv: .nan, nrSamplingScale: 1, nrGridOrigin: origin)
    }
    let sameGrid = await session.accepts(width: 8, height: 8, exports: exports(SIMD2(1, 0)))
    let otherGrid = await session.accepts(width: 8, height: 8, exports: exports(.zero))
    XCTAssertTrue(sameGrid)
    XCTAssertFalse(otherGrid)
    await session.close()
  }
}
