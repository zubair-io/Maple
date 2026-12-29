import CoreGraphics
import ImageIO
import MapleCore
import UniformTypeIdentifiers
import XCTest

@testable import Maple
@testable import MapleLibraryUI

/// #5762 ports of the Preview page's still loading (#3957, #5432): a saved
/// edit reloads both tiers, and a failed display tier is retried until it
/// lands, or stops on "not found".
@MainActor
final class PreviewStillLoaderTests: XCTestCase {
  func testASaveReloadsTheThumbnailAndTheDisplayTier() async throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(
      UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let url = directory.appendingPathComponent("photo.png")
    try encodedImage(size: 32).write(to: url)
    await ThumbnailDiskCache.shared.configure(folderURL: directory)
    await ThumbnailDiskCache.shared.storeThumbnailData(try encodedImage(size: 8), for: url)
    let sink = LocalDisplayPreviewSink(
      previewURL: MapleSidecarPaths.previewURL(for: url), assetURL: url)
    await sink.write(try encodedImage(size: 32))

    let loader = PreviewStillLoader(asset: AssetRef(url: url), source: nil, provider: .local())
    loader.prepare(for: loader.reloadKey)
    await loader.loadFirstPaint(displayTierDimension: 2048, isVisible: true)
    XCTAssertEqual(loader.image?.width, 8)
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 32)
    XCTAssertTrue(loader.isDisplayTierSettled)

    let before = loader.reloadKey
    await ThumbnailDiskCache.shared.storeThumbnailData(try encodedImage(size: 16), for: url)
    await sink.write(try encodedImage(size: 64))
    DevelopedImageRevision.shared.didPersist(for: url)
    XCTAssertNotEqual(loader.reloadKey, before, "the page's loads restart")

    loader.prepare(for: loader.reloadKey)
    XCTAssertEqual(loader.image?.width, 32, "the old still stays until the new one lands")
    XCTAssertFalse(loader.isDisplayTierSettled)
    loader.prepare(for: loader.reloadKey)
    XCTAssertFalse(loader.isDisplayTierSettled, "the second load of the reload resets nothing")
    await loader.loadFirstPaint(displayTierDimension: 2048, isVisible: true)
    XCTAssertEqual(loader.image?.width, 16)
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 64)
  }

  /// #5764: the editor's still holds until something at least as sharp lands,
  /// and never stands in for the display tier, which still loads.
  func testAStillHandedBackKeepsItsPlaceUntilTheDisplayTierLands() async throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(
      UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let url = directory.appendingPathComponent("photo.png")
    try encodedImage(size: 40).write(to: url)
    await ThumbnailDiskCache.shared.configure(folderURL: directory)
    await ThumbnailDiskCache.shared.storeThumbnailData(try encodedImage(size: 8), for: url)
    let sink = LocalDisplayPreviewSink(
      previewURL: MapleSidecarPaths.previewURL(for: url), assetURL: url)
    await sink.write(try encodedImage(size: 40))
    let handed = try XCTUnwrap(
      CGImageSourceCreateWithData(try encodedImage(size: 24) as CFData, nil).flatMap {
        CGImageSourceCreateImageAtIndex($0, 0, nil)
      })

    let loader = PreviewStillLoader(asset: AssetRef(url: url), source: nil, provider: .local())
    loader.showHandedOff(CanvasHandoffStill(image: handed, isDisplayPreview: true))
    loader.prepare(for: loader.reloadKey)
    await loader.loadFirstPaint(displayTierDimension: 2048, isVisible: true)
    XCTAssertTrue(loader.image === handed, "the smaller thumbnail does not replace it")
    XCTAssertFalse(loader.isDisplayTierSettled)
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 40)
  }

  /// The editor's own picture could not be read, and its edit is a tight crop:
  /// the saved preview is smaller than the still the editor opened with.
  func testASmallerSavedPreviewReplacesTheStillTheEditorOpenedWith() async throws {
    let source = ScriptedPreviewSource(
      [.bytes(try encodedImage(size: 48))], thumb: try encodedImage(size: 32))
    let loader = PreviewStillLoader(asset: makeShareRef(), source: source, provider: .local())
    let opened = try decoded(size: 64)
    loader.showHandedOff(CanvasHandoffStill(image: opened, isDisplayPreview: true))
    loader.prepare(for: loader.reloadKey)
    await loader.loadFirstPaint(displayTierDimension: 2048, isVisible: true)
    XCTAssertTrue(loader.image === opened, "the thumbnail does not replace it")
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 48)
    await loader.loadFirstPaint(displayTierDimension: 2048, isVisible: true)
    XCTAssertEqual(loader.image?.width, 48, "no thumbnail comes back over it")
  }

  /// Closing the editor: its own picture replaces the preview from before the
  /// edit, and nothing older or smaller comes back over it.
  func testTheEditorsOwnPictureIsNotReplacedByASavedOne() async throws {
    let source = ScriptedPreviewSource([
      .bytes(try encodedImage(size: 32)), .bytes(try encodedImage(size: 90)),
      .bytes(try encodedImage(size: 64)), .bytes(try encodedImage(size: 60)),
    ])
    let loader = PreviewStillLoader(asset: makeShareRef(), source: source, provider: .local())
    loader.prepare(for: "opened")
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 32)

    let developed = try decoded(size: 64)
    loader.showHandedOff(
      CanvasHandoffStill(
        image: developed, isDisplayPreview: false, developedFrom: AdjustmentModel()))
    XCTAssertTrue(loader.image === developed)
    XCTAssertTrue(loader.isDisplayTierSettled, "zoomed past it, the photo renders at once")

    // A page made anew, as on the Mac: the preview on disk predates the edit.
    let fresh = PreviewStillLoader(asset: makeShareRef(), source: source, provider: .local())
    fresh.showHandedOff(
      CanvasHandoffStill(
        image: developed, isDisplayPreview: false, developedFrom: AdjustmentModel()))
    fresh.prepare(for: "opened")
    await fresh.loadDisplayTier(maxDimension: 2048)
    XCTAssertTrue(fresh.image === developed, "a larger preview from before the edit")

    fresh.prepare(for: "saved")
    await fresh.loadDisplayTier(maxDimension: 2048)
    XCTAssertTrue(fresh.image === developed, "the saved preview is the same, compressed")
  }

  /// A photo on a server reloads twice for one save: when the app has sent
  /// the preview, and when Maple has finished saving.
  func testNoReloadOfItsOwnSaveReplacesTheEditorsPicture() async throws {
    let asset = makeShareRef()
    let source = ScriptedPreviewSource(
      [.bytes(try encodedImage(size: 80))], thumb: try encodedImage(size: 32))
    let loader = PreviewStillLoader(asset: asset, source: source, provider: .local())
    loader.prepare(for: "opened")
    await loader.loadFirstPaint(displayTierDimension: 2048, isVisible: true)
    XCTAssertEqual(loader.image?.width, 32)

    let developed = try decoded(size: 64)
    loader.showHandedOff(
      CanvasHandoffStill(
        image: developed, isDisplayPreview: false, developedFrom: AdjustmentModel()))
    for reload in ["preview sent", "saved", "saved again in the background"] {
      loader.prepare(for: reload)
      XCTAssertTrue(
        loader.isDisplayTierSettled, "zoomed past it, the photo renders after: \(reload)")
      await loader.loadFirstPaint(displayTierDimension: 2048, isVisible: true)
      XCTAssertTrue(loader.image === developed, "the thumbnail after: \(reload)")
      await loader.loadDisplayTier(maxDimension: 2048)
      XCTAssertTrue(loader.image === developed, "the saved preview after: \(reload)")
    }
    let calls = await source.calls
    XCTAssertEqual(calls, 0, "nothing is fetched that would not be shown")

    let next = try decoded(size: 48)
    loader.showHandedOff(
      CanvasHandoffStill(image: next, isDisplayPreview: false, developedFrom: AdjustmentModel()))
    XCTAssertTrue(loader.image === next, "the next edit shows")
  }

  /// The next edit closed without a picture of it. Its save reloads the page
  /// before the editor is gone, or only after.
  func testAnEditClosedWithoutAPictureIsLoadedWhenItsSaveCameFirst() async throws {
    try await editClosedWithoutAPicture(savedFirst: true)
  }

  func testAnEditClosedWithoutAPictureIsLoadedWhenItsSaveCameLast() async throws {
    try await editClosedWithoutAPicture(savedFirst: false)
  }

  private func editClosedWithoutAPicture(savedFirst: Bool) async throws {
    let source = ScriptedPreviewSource([.bytes(try encodedImage(size: 48))])
    let loader = PreviewStillLoader(asset: makeShareRef(), source: source, provider: .local())
    loader.prepare(for: loader.reloadKey)
    let first = edited(exposure: 1)
    let picture = try decoded(size: 64)
    loader.showHandedOff(
      CanvasHandoffStill(image: picture, isDisplayPreview: false, developedFrom: first))

    if savedFirst {
      // Its reload runs while the picture still keeps every load out.
      DevelopedImageRevision.shared.didReplaceThumbnail(of: loader.asset)
      loader.prepare(for: loader.reloadKey)
      await loader.loadDisplayTier(maxDimension: 2048)
      XCTAssertTrue(loader.image === picture)
    }
    let before = loader.reloadKey
    loader.releaseEditorPicture(unlessShowing: edited(exposure: 2))
    XCTAssertNotEqual(loader.reloadKey, before, "the page's loads restart")
    XCTAssertTrue(loader.image === picture, "nothing goes blank meanwhile")
    if !savedFirst { DevelopedImageRevision.shared.didReplaceThumbnail(of: loader.asset) }
    loader.prepare(for: loader.reloadKey)
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 48, "the new edit, though its preview is smaller")
  }

  /// A page made anew, as on the Mac, gets the still the editor opened with.
  func testAnOutdatedPictureHandedToANewPageGivesWay() async throws {
    let source = ScriptedPreviewSource([.bytes(try encodedImage(size: 48))])
    let loader = PreviewStillLoader(asset: makeShareRef(), source: source, provider: .local())
    let picture = try decoded(size: 64)
    loader.showHandedOff(
      CanvasHandoffStill(
        image: picture, isDisplayPreview: true, developedFrom: edited(exposure: 1)))
    loader.releaseEditorPicture(unlessShowing: edited(exposure: 2))
    loader.prepare(for: loader.reloadKey)
    XCTAssertTrue(loader.image === picture)
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 48)
  }

  /// A load that began before the release may land just after it.
  func testAnOlderLoadLandingAfterTheReleaseDoesNotStand() async throws {
    let source = ScriptedPreviewSource([
      .bytes(try encodedImage(size: 40)), .bytes(try encodedImage(size: 48)),
    ])
    let loader = PreviewStillLoader(asset: makeShareRef(), source: source, provider: .local())
    loader.prepare(for: loader.reloadKey)
    let picture = try decoded(size: 64)
    loader.showHandedOff(
      CanvasHandoffStill(
        image: picture, isDisplayPreview: false, developedFrom: edited(exposure: 1)))
    loader.releaseEditorPicture(unlessShowing: edited(exposure: 2))
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 40)
    loader.prepare(for: loader.reloadKey)
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 48, "the page's own load still runs")
  }

  func testReopeningWithoutAnEditKeepsTheEditorsPicture() async throws {
    let source = ScriptedPreviewSource([.bytes(try encodedImage(size: 80))])
    let loader = PreviewStillLoader(asset: makeShareRef(), source: source, provider: .local())
    loader.prepare(for: loader.reloadKey)
    let edits = edited(exposure: 1)
    let picture = try decoded(size: 64)
    loader.showHandedOff(
      CanvasHandoffStill(image: picture, isDisplayPreview: false, developedFrom: edits))
    XCTAssertEqual(loader.handoffStill?.developedFrom, edits, "the editor opens with it")

    let before = loader.reloadKey
    loader.releaseEditorPicture(unlessShowing: edits)
    XCTAssertEqual(loader.reloadKey, before)
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertTrue(loader.image === picture)
    let calls = await source.calls
    XCTAssertEqual(calls, 0)
  }

  private func edited(exposure: Double) -> AdjustmentModel {
    var model = AdjustmentModel()
    model.exposure = exposure
    return model
  }

  private func decoded(size: Int) throws -> CGImage {
    let data = try encodedImage(size: size) as CFData
    return try XCTUnwrap(
      CGImageSourceCreateWithData(data, nil).flatMap {
        CGImageSourceCreateImageAtIndex($0, 0, nil)
      })
  }

  func testAFailedDisplayTierIsRetriedUntilItLands() async throws {
    let script = ScriptedPreviewSource([.unreachable, .bytes(try encodedImage(size: 48))])
    let loader = PreviewStillLoader(
      asset: makeShareRef(), source: script, provider: .local())
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertEqual(loader.image?.width, 48, "the failed read must be retried, not final")
    let calls = await script.calls
    XCTAssertEqual(calls, 2)
  }

  func testANotFoundDisplayTierSettlesWithoutRetrying() async throws {
    let script = ScriptedPreviewSource([.missing])
    let loader = PreviewStillLoader(
      asset: makeShareRef(), source: script, provider: .local())
    await loader.loadDisplayTier(maxDimension: 2048)
    XCTAssertTrue(loader.isDisplayTierSettled, "zooming past the still may now render")
    await loader.loadDisplayTier(maxDimension: 2048)
    let calls = await script.calls
    XCTAssertEqual(calls, 1, "a revisit does not repeat the missing read")
  }

  func testATransientFailureLetsTheRenderStartWhileItRetries() async throws {
    let script = ScriptedPreviewSource([.unreachable])
    let loader = PreviewStillLoader(
      asset: makeShareRef(), source: script, provider: .local())
    let retrying = Task { await loader.loadDisplayTier(maxDimension: 2048) }
    let deadline = ContinuousClock.now.advanced(by: .seconds(5))
    while !loader.isDisplayTierSettled, ContinuousClock.now < deadline {
      try await Task.sleep(for: .milliseconds(10))
    }
    retrying.cancel()
    XCTAssertTrue(loader.isDisplayTierSettled)
    XCTAssertNil(loader.image)
  }

  /// A single-tier source's display tier is one artifact: the visible page's
  /// own display-tier load fetches it, so its first paint must not as well.
  func testTheVisiblePageDoesNotFetchASingleTierTwice() async throws {
    let script = ScriptedPreviewSource([.bytes(try encodedImage(size: 48))])
    let visible = PreviewStillLoader(
      asset: makeShareRef(), source: script, provider: .local())
    await visible.loadFirstPaint(displayTierDimension: 2048, isVisible: true)
    let afterVisible = await script.calls
    XCTAssertEqual(afterVisible, 0)

    let neighbour = PreviewStillLoader(
      asset: makeShareRef(), source: script, provider: .local())
    await neighbour.loadFirstPaint(displayTierDimension: 2048, isVisible: false)
    XCTAssertEqual(neighbour.image?.width, 48, "a neighbour with no thumbnail still paints")
  }

  // MARK: Fixtures

  private func makeShareRef() -> AssetRef {
    AssetRef(
      displayName: "IMG_0.dng",
      hintExtension: "dng",
      stableID: "smb:/photos/Library/IMG_\(UUID().uuidString).dng",
      thumbnailProvenance: .smb,
      bytesProvider: { Data() }
    )
  }

  private func encodedImage(size: Int) throws -> Data {
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
    context.setFillColor(CGColor(red: 0, green: 0.6, blue: 0.2, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: size, height: size))
    let image = try XCTUnwrap(context.makeImage())
    let data = NSMutableData()
    let destination = try XCTUnwrap(
      CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil))
    CGImageDestinationAddImage(destination, image, nil)
    XCTAssertTrue(CGImageDestinationFinalize(destination))
    return data as Data
  }
}

/// Serves scripted display-tier reads in order, repeating the last.
private actor ScriptedPreviewSource: ImageSource {
  enum Step {
    case bytes(Data)
    case missing
    case unreachable
  }

  private let steps: [Step]
  private let thumb: Data?
  private(set) var calls = 0

  init(_ steps: [Step], thumb: Data? = nil) {
    self.steps = steps
    self.thumb = thumb
  }

  func images() async throws -> [ImageRef] { [] }
  func thumb(for ref: ImageRef) async throws -> Data? { thumb }
  func rawBytes(for ref: ImageRef) async throws -> Data { Data() }
  func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}

  func preview(for ref: ImageRef) async throws -> Data? {
    defer { calls += 1 }
    switch steps[min(calls, steps.count - 1)] {
    case .bytes(let data): return data
    case .missing: return nil
    case .unreachable: throw URLError(.timedOut)
    }
  }
}
