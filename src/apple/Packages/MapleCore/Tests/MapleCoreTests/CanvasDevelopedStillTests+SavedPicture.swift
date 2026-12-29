// CanvasDevelopedStillTests+SavedPicture.swift — the preview and thumbnail
// saved as the editor closes, and the picture an agent gets, show a cropped
// photo's masks where the canvas shows them (#6884).

import CoreImage
import XCTest

@testable import MapleCore
@testable import MapleEditModel
@testable import MapleRender

private actor LastPreview: DisplayPreviewSink {
  private var bytes: Data?
  func write(_ bytes: Data) async { self.bytes = bytes }
  func take() -> Data? {
    defer { bytes = nil }
    return bytes
  }
}

extension CanvasDevelopedStillTests {
  func testTheSavedPreviewOfACroppedPhotoHasItsMasksInPlace() async throws {
    let sink = LastPreview()
    // The saved preview is a lossy AVIF. A mask switched off in the panel is
    // still in the sidecar, so it stays in.
    try await assertMasksInPlace(within: 2, showsDisabledMasks: true, previewSink: sink) {
      session in
      await session.refreshThumbnailFromCurrentGpuFrame()
      let written = await sink.take()
      return try XCTUnwrap(CIImage(data: XCTUnwrap(written)))
    }
  }

  func testTheAgentSnapshotOfACroppedPhotoHasItsMasksInPlace() async throws {
    try await assertMasksInPlace(within: 0.75, showsDisabledMasks: false) { session in
      let snapshot = await session.agentCanvasSnapshot()
      return try XCTUnwrap(snapshot)
    }
  }

  /// The reference is the whole photo, rendered and then cropped.
  private func assertMasksInPlace(
    within limit: Double, showsDisabledMasks: Bool,
    previewSink: (any DisplayPreviewSink)? = nil,
    picture: @MainActor (EditSession) async throws -> CIImage
  ) async throws {
    let window = try cropWindow()
    var model = AdjustmentModel()
    model.profile = .neutral
    model.crop = crop
    model.localAdjustments = [mask]
    var plain = model
    plain.localAdjustments = []
    let (session, driver) = try await makeCanvas(
      of: model, size: window.size, previewSink: previewSink)
    let masked = slice(
      try await render(model, size: full, for: session, colors: .srgb), window: window)
    let unmasked = slice(
      try await render(plain, size: full, for: session, colors: .srgb), window: window)
    XCTAssertGreaterThan(meanDifference(masked, unmasked), 4, "the mask shows")

    let shown = try srgb(of: await picture(session), size: window.size)
    XCTAssertLessThan(meanDifference(shown, masked), limit)

    session.disabledMaskIds = [mask.id]
    let disabled = try srgb(of: await picture(session), size: window.size)
    XCTAssertLessThan(
      meanDifference(disabled, showsDisabledMasks ? masked : unmasked), limit,
      "with the mask switched off")
    await driver.closeSession()
  }

  private func srgb(of image: CIImage, size: CGSize) throws -> [UInt8] {
    XCTAssertEqual(image.extent.size, size)
    let (width, height) = (Int(size.width), Int(size.height))
    var rgba = [UInt8](repeating: 0, count: width * height * 4)
    CIContext().render(
      image, toBitmap: &rgba, rowBytes: width * 4, bounds: image.extent, format: .RGBA8,
      colorSpace: try XCTUnwrap(CGColorSpace(name: CGColorSpace.sRGB)))
    return rgba.enumerated().filter { $0.offset % 4 != 3 }.map(\.element)
  }
}
