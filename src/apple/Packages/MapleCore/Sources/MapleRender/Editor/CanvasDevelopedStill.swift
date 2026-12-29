// CanvasDevelopedStill.swift — the editor hands Preview the photo it drew.
//
// Closing the editor used to hand back the still it opened with, so Preview
// went from the developed photo to an older, smaller one and then loaded the
// saved preview over it. The picture on the canvas is read back once, as the
// editor closes, and never before: opening and editing do no extra work.

import CoreGraphics
import CoreImage
import Foundation

extension EditorState {
  /// How long closing waits for the picture. The canvas stays on screen
  /// meanwhile, without its tools, so the wait shows as the photo alone. Past
  /// it Preview gets the still the editor opened with.
  static let developedStillLimit: Duration = .seconds(2)

  /// `handOffCanvas()` with the picture on the canvas as the still. The edit
  /// starts saving at once, not after the read.
  public func handOffDevelopedCanvas() async {
    handOffCanvas()
    let session = self.session
    Task.detached { await session.flushPendingSidecarWrite() }
    let edits = session.model
    let reading = Task { await session.developedStill() }
    guard let image = await reading.value(within: Self.developedStillLimit) else { return }
    session.canvasHandoff = zoom.handoff(
      still: CanvasHandoffStill(image: image, isDisplayPreview: false, developedFrom: edits))
  }
}

extension EditSession {
  /// The developed photo as the canvas shows it, edits and crop applied.
  /// `nil` until a full render of the current model is on the canvas.
  func developedStill() async -> CGImage? {
    let wanted = model
    // An edit or a crop just applied may still be on its way to the canvas.
    _ = await latestRenderSchedule?.value
    await renderActor.awaitCurrentRenderIfInFlight()
    // A render that failed leaves the picture from before the edit up.
    guard model == wanted, renderError == nil, !isFullQualityDecoding,
      !wanted.awaitsImportedAutoPair
    else { return nil }
    if gpuFramePresented, !gpuPresentFailed { return await gpuStill(of: wanted) }
    guard previewIsFullRender, let preview = renderedPreview else { return nil }
    return await Task.detached(priority: .userInitiated) { Self.raster(preview) }.value
  }

  private func gpuStill(of wanted: AdjustmentModel) async -> CGImage? {
    guard let driver = gpuLiveDriver else { return nil }
    let snapshot = await renderActor.snapshot(forAsset: asset, liveModel: decodeKey(wanted))
    let isRaw = await renderActor.resolvedIsRaw(for: asset.id) ?? asset.isRaw
    let identity = GpuUploadIdentity(
      decodeGeneration: snapshot.decodeGeneration, crop: wanted.crop)
    // As the live present draws them: masks in place on the cropped upload,
    // the ones switched off left out.
    let shown = await renderModel(
      remappedThrough: .cropToFullFrame(wanted.crop, nativeSize: nativeImageSize))
    // The upload outlives a decode that failed: only one made for this model
    // shows its edits (as `refreshThumbnailFromCurrentGpuFrame` checks too).
    guard model == wanted, snapshot.image != nil, snapshot.isFresh,
      !isRaw
        || (snapshot.profile == wanted.profile && snapshot.autoExposure == wanted.autoExposure),
      driver.isOpen(coveringWidth: 1, height: 1, identity: identity)
    else { return nil }
    guard let live = driver.session, let size = driver.sessionDims else { return nil }
    let revision = driver.sessionRevision
    // The canvas's own colors: the driver's sRGB readback would clip vivid ones.
    let colors = CanvasColorSpace.current
    // The white balance anchor of the live present, whose chain this reruns.
    let bytes = try? await live.renderToBuffer(
      model: shown,
      asShotCCT: isRaw ? (wbDeltaAnchor?.temperature ?? asShotCCT) : 6500,
      asShotTint: isRaw ? (wbDeltaAnchor?.tint ?? asShotTint) : 0,
      inputShape: driver.inputShape, wbFrame: driver.uploadedWbFrame, targetColorSpace: colors)
    guard let bytes, revision == driver.sessionRevision, model == wanted else { return nil }
    return Self.still(rgb: bytes, width: size.width, height: size.height, colors: colors)
  }

  /// A readback, three bytes to a pixel, as an image.
  nonisolated static func still(
    rgb: [UInt8], width: Int, height: Int, colors: CanvasColorSpace
  ) -> CGImage? {
    guard width > 0, height > 0, rgb.count == width * height * 3,
      let space = CGColorSpace(
        name: colors == .displayP3 ? CGColorSpace.displayP3 : CGColorSpace.sRGB),
      let provider = CGDataProvider(data: Data(rgb) as CFData)
    else { return nil }
    return CGImage(
      width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 24,
      bytesPerRow: width * 3, space: space,
      bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.none.rawValue), provider: provider,
      decode: nil, shouldInterpolate: true, intent: .defaultIntent)
  }

  private nonisolated static func raster(_ image: CIImage) -> CGImage? {
    CGColorSpace(name: CGColorSpace.displayP3).flatMap {
      CIContext().createCGImage(image, from: image.extent, format: .RGBA8, colorSpace: $0)
    }
  }
}

extension Task where Failure == Never {
  /// The value, or `nil` once `limit` has passed. The task itself runs on.
  @MainActor
  func value<Wrapped: Sendable>(within limit: Duration) async -> Wrapped?
  where Success == Wrapped? {
    await withCheckedContinuation { continuation in
      let answer = FirstAnswer(continuation)
      Task<Void, Never> { @MainActor in answer.give(await self.value) }
      Task<Void, Never> { @MainActor in
        try? await Task<Never, Never>.sleep(for: limit)
        answer.give(nil)
      }
    }
  }
}

@MainActor
private final class FirstAnswer<Value: Sendable> {
  private var continuation: CheckedContinuation<Value?, Never>?

  init(_ continuation: CheckedContinuation<Value?, Never>) {
    self.continuation = continuation
  }

  func give(_ value: Value?) {
    continuation?.resume(returning: value)
    continuation = nil
  }
}
