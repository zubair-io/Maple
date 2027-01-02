// CropNrGridOriginTests.swift — #6246: the render params and the GPU-live
// session carry the origin of the 2×2 grid chroma is denoised on.

import XCTest

@testable import MapleCore
@testable import MapleRender

final class CropNrGridOriginTests: XCTestCase {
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
