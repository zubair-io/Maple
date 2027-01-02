// CanvasDevelopedStillTests.swift — the picture the closing editor hands
// Preview is the one on the canvas, with everything the canvas draws (#6877).

import CoreImage
import XCTest

@testable import MapleCore
@testable import MapleEditModel
@testable import MapleRender

@MainActor
final class CanvasDevelopedStillTests: XCTestCase {
  let full = CGSize(width: 512, height: 384)
  let crop = Crop(top: 0.2, left: 0.25, bottom: 0.85, right: 0.8, angle: 0)
  let mask = LocalAdjustment(
    mask: .radial(
      center: MaskPoint(x: 0.55, y: 0.45), radii: MaskPoint(x: 0.3, y: 0.2),
      angle: 0.4, feather: 0.5, invert: false),
    adjustments: PartialAdjustments(exposure: 2.0, saturation: -40))

  /// The canvas of a cropped photo renders only the part around the crop,
  /// while masks are saved in the whole photo's frame and the export renders
  /// the vignette and grain over it (#6936). The reference is the whole
  /// photo, rendered and then cropped.
  func testACroppedPhotoShowsItsPartOfTheWholePhotosEffects() async throws {
    let window = try cropWindow()
    for set in [
      { $0.vignetteAmount = -80 }, { $0.grainAmount = 80 },
    ] as [(inout AdjustmentModel) -> Void] {
      var model = AdjustmentModel()
      model.profile = .neutral
      model.crop = crop
      var plain = model
      set(&model)
      let (session, driver) = try await makeCanvas(of: model, size: window.size)
      let developed = await session.developedStill()
      let handed = try rgb(of: XCTUnwrap(developed))
      let reference = slice(try await render(model, size: full, for: session), window: window)
      XCTAssertLessThan(meanDifference(handed, reference), 0.75)
      plain.crop = .identity
      let without = slice(try await render(plain, size: full, for: session), window: window)
      XCTAssertGreaterThan(meanDifference(reference, without), 2, "the effect shows")
      await driver.closeSession()
    }
  }

  func testAMaskOnACroppedPhotoIsWhereTheCanvasShowsIt() async throws {
    let window = try cropWindow()
    var model = AdjustmentModel()
    model.profile = .neutral
    model.crop = crop
    model.localAdjustments = [mask]
    let (session, driver) = try await makeCanvas(of: model, size: window.size)

    let developed = await session.developedStill()
    let handed = try rgb(of: XCTUnwrap(developed))
    let whole = try await render(model, size: full, for: session)
    let reference = slice(whole, window: window)
    XCTAssertLessThan(meanDifference(handed, reference), 0.75)

    // A mask that is switched off is not on the canvas either.
    session.setMaskEnabled(id: mask.id, enabled: false)
    let without = await session.developedStill()
    var plain = model
    plain.localAdjustments = []
    let unmasked = try await render(plain, size: full, for: session)
    XCTAssertLessThan(
      meanDifference(try rgb(of: XCTUnwrap(without)), slice(unmasked, window: window)), 0.75)
    XCTAssertGreaterThan(
      meanDifference(reference, slice(unmasked, window: window)), 4, "the mask shows")
    await driver.closeSession()
  }

  /// The upload stays open when the decode an edit needs fails. It shows the
  /// photo from before that edit, which Preview would then keep.
  func testAnUploadFromBeforeAFailedDecodeIsNotHandedOver() async throws {
    let model = AdjustmentModel()
    let (session, driver) = try await makeCanvas(of: model, size: full)
    let current = await session.developedStill()
    XCTAssertNotNil(current)

    session.model.highlightRecovery = .off
    session.renderError = nil
    let stale = await session.developedStill()
    XCTAssertNil(stale)
    await driver.closeSession()
  }

  /// The same without the GPU: the last good render stays up, still marked
  /// complete, when the next one fails. The photo has no file, so it does.
  func testARenderFromBeforeAFailedOneIsNotHandedOver() async {
    let session = EditSession.preview()
    session.nativeImageSize = full
    session.renderedPreview = CIImage(color: .red).cropped(to: CGRect(origin: .zero, size: full))
    session.previewIsFullRender = true
    let current = await session.developedStill()
    XCTAssertNotNil(current)

    session.previewSize = CGSize(width: 300, height: 200)
    session.model.exposure = 1
    let stale = await session.developedStill()
    XCTAssertNotNil(session.renderError)
    XCTAssertTrue(session.previewIsFullRender)
    XCTAssertNil(stale)
  }

  /// From 100% the canvas has a sharp patch over the photo. It isn't in the
  /// picture handed over: Preview opens at the same place on the same session
  /// and draws that patch itself.
  func testTheSharpPatchStaysUpInPreview() {
    let session = EditSession.preview()
    session.nativeImageSize = CGSize(width: 6000, height: 4000)
    let state = EditorState(session: session)
    state.zoom.viewportChanged(points: CGSize(width: 402, height: 874), displayScale: 3)
    state.zoom.zoomToScale(1)
    let patch = CIImage(color: .red).cropped(to: CGRect(x: 0, y: 0, width: 4, height: 4))
    session.nativeDetailPreview = patch
    session.nativeDetailSourceRect = session.viewportSourceRect.insetBy(dx: -200, dy: -200)

    state.handOffCanvas()
    let preview = CanvasZoomController(session: session, rendersSession: false)
    preview.receive(session.takeCanvasHandoff()!)
    session.canvasLayerReplaced()
    preview.startRenderingSession()
    XCTAssertTrue(session.nativeDetailPreview === patch)
    XCTAssertEqual(session.pixelScale, 1, accuracy: 0.0001)
  }

  // MARK: - Helpers

  func cropWindow() throws -> CGRect {
    let yUp = try XCTUnwrap(CropImageStage.cropRect(crop, bufferSize: full, nativeSize: full))
    return CGRect(
      x: yUp.minX, y: full.height - yUp.maxY, width: yUp.width, height: yUp.height)
  }

  /// A session whose canvas holds a flat gray upload of `size`.
  func makeCanvas(
    of model: AdjustmentModel, size: CGSize, previewSink: (any DisplayPreviewSink)? = nil
  ) async throws -> (EditSession, GpuLiveDriver) {
    let session = EditSession(
      asset: AssetRef.preview(displayName: "IMG_0042.dng"), model: model, previewSink: previewSink)
    session.nativeImageSize = full
    session.hasLoadedSidecar = true
    let driver = GpuLiveDriver()
    session.gpuLiveDriver = driver
    await session.renderActor._testSeedDecodedCache(
      asset: session.asset,
      decoded: CIImage(color: .gray).cropped(to: CGRect(origin: .zero, size: full)),
      rawResolution: full, bakedModel: session.decodeKey(model), profile: model.profile,
      autoExposure: model.autoExposure)
    let snapshot = await session.renderActor.snapshot(
      forAsset: session.asset, liveModel: session.decodeKey(model))
    let cut = GpuCutRequest(
      crop: model.crop, decoded: full, nativeSize: full, targetSize: nil, model: model)?.cut()
    XCTAssertEqual(cut.map { CGSize(width: $0.shown.x, height: $0.shown.y) } ?? size, size)
    let upload = cut.map { CGSize(width: $0.size.x, height: $0.size.y) } ?? size
    let pixels = flat(upload)
    try await driver.open(
      width: Int(upload.width), height: Int(upload.height),
      identity: GpuUploadIdentity(
        decodeGeneration: snapshot.decodeGeneration, crop: model.crop), cut: cut
    ) { pixels }
    session.gpuFramePresented = true
    return (session, driver)
  }

  func render(
    _ model: AdjustmentModel, size: CGSize, for session: EditSession,
    colors: CanvasColorSpace = .current
  ) async throws -> [UInt8] {
    let live = try GpuLiveSession(
      pixels: flat(size), width: Int(size.width), height: Int(size.height))
    let bytes = try await live.renderToBuffer(
      model: model, asShotCCT: session.asShotCCT, asShotTint: session.asShotTint,
      targetColorSpace: colors)
    await live.close()
    return try XCTUnwrap(bytes)
  }

  private func flat(_ size: CGSize) -> [Float] {
    (0..<Int(size.width * size.height)).flatMap { _ in [0.25, 0.18, 0.12, 1] as [Float] }
  }

  private func rgb(of image: CGImage) throws -> [UInt8] {
    let data = try XCTUnwrap(image.dataProvider?.data as Data?)
    return [UInt8](data)
  }

  func slice(_ pixels: [UInt8], window: CGRect) -> [UInt8] {
    (Int(window.minY)..<Int(window.maxY)).flatMap { y in
      let row = (y * Int(full.width) + Int(window.minX)) * 3
      return pixels[row..<(row + Int(window.width) * 3)]
    }
  }

  func meanDifference(_ a: [UInt8], _ b: [UInt8]) -> Double {
    XCTAssertEqual(a.count, b.count)
    let total = zip(a, b).reduce(0) { $0 + abs(Int($1.0) - Int($1.1)) }
    return Double(total) / Double(max(a.count, 1))
  }
}
