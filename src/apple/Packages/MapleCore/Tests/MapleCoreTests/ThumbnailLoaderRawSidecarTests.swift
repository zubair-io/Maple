import CoreImage
import Foundation
import XCTest

@testable import MapleCore
@testable import MapleEditModel
@testable import MapleFormats
@testable import MapleRender

final class ThumbnailLoaderRawSidecarTests: XCTestCase {
  private let fm = FileManager.default
  private var root: URL!
  private var raw: URL!

  override func setUpWithError() throws {
    root = fm.temporaryDirectory.appendingPathComponent("raw-derivative-\(UUID())")
    try fm.createDirectory(at: root, withIntermediateDirectories: true)
    raw = root.appendingPathComponent("photo-\(UUID()).dng")
    try fm.copyItem(
      at: try XCTUnwrap(rawDerivativeFixture("test-fixtures/batch-transfer/source.dng")), to: raw)
  }

  override func tearDownWithError() throws {
    try fm.removeItem(at: root)
  }

  private func eventually(_ condition: () async -> Bool) async -> Bool {
    for _ in 0..<200 {
      if await condition() { return true }
      try? await Task.sleep(nanoseconds: 50_000_000)
    }
    return false
  }

  @discardableResult
  private func writeSidecar(_ model: AdjustmentModel) throws -> Data {
    let xml = Data(XMPSerializer.serialize(model: model, culling: CullingState()).utf8)
    try xml.write(to: SidecarPath.sidecarURL(for: raw))
    return xml
  }

  private func decodedPixels(_ bytes: Data) throws -> Data {
    let image = try XCTUnwrap(CIImage(data: bytes))
    let width = Int(image.extent.width)
    let height = Int(image.extent.height)
    var pixels = Data(count: width * height * 4)
    pixels.withUnsafeMutableBytes {
      CIContext().render(
        image, toBitmap: $0.baseAddress!, rowBytes: width * 4,
        bounds: image.extent, format: .RGBA8, colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!)
    }
    return pixels
  }

  private func expected(_ model: AdjustmentModel, quality: CGFloat, film: Bool = false) throws
    -> Data
  {
    // Native RAW+XMP output is the oracle. This tiny fixture needs no resize,
    // so the expected encode bypasses the loader's scaling helper.
    let lut = film ? FilmLutStore(bundle: .module).lattice(for: model.filmLook) : nil
    let image = try PipelineRenderer.render(
      rawPath: raw, xmpPath: SidecarPath.sidecarURL(for: raw),
      quality: .preview, filmLut: lut)
    let provider = try XCTUnwrap(CGDataProvider(data: image.pixels as CFData))
    let cg = try XCTUnwrap(
      CGImage(
        width: image.width, height: image.height,
        bitsPerComponent: 8, bitsPerPixel: 24, bytesPerRow: image.width * 3,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.none.rawValue),
        provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent))
    return try XCTUnwrap(
      ThumbnailEncoder.encode(CIImage(cgImage: cg), ctx: CIContext(), quality: quality))
  }

  func testColdThumbnailAndDisplayPreviewMatchAuthoredRawPixelsAndPreserveFiles() async throws {
    let original = try Data(contentsOf: raw)
    let model = AdjustmentModel(exposure: -2, highlights: -65)
    let xml = try writeSidecar(model)
    let thumbExpected = try expected(model, quality: MapleThumbCacheKey.onShareThumbAVIFQuality)
    let previewExpected = try expected(model, quality: ThumbnailLoader.displayPreviewAvifQuality)
    await ThumbnailDiskCache.shared.configure(folderURL: root)
    let loader = ThumbnailLoader()
    let thumbResult = await loader.load(for: raw)
    let thumb = try XCTUnwrap(thumbResult)
    XCTAssertEqual(try decodedPixels(thumb), try decodedPixels(thumbExpected))
    let thumbPath = MapleSidecarPaths.thumbURL(for: raw)
    XCTAssertEqual(try Data(contentsOf: thumbPath), thumb)
    let thumbMtime = try fm.attributesOfItem(atPath: thumbPath.path)[.modificationDate] as? Date
    let warm = await loader.load(for: raw)
    XCTAssertEqual(warm, thumb)
    XCTAssertEqual(
      try fm.attributesOfItem(atPath: thumbPath.path)[.modificationDate] as? Date, thumbMtime)

    let previewResult = await loader.loadDisplayPreview(for: AssetRef(url: raw))
    let preview = try XCTUnwrap(previewResult)
    XCTAssertEqual(try decodedPixels(preview), try decodedPixels(previewExpected))
    let previewPath = MapleSidecarPaths.previewURL(for: raw)
    XCTAssertEqual(try Data(contentsOf: previewPath), preview)
    let previewMtime = try fm.attributesOfItem(atPath: previewPath.path)[.modificationDate] as? Date
    let warmPreview = await loader.loadDisplayPreview(for: AssetRef(url: raw))
    XCTAssertEqual(warmPreview, preview)
    XCTAssertEqual(
      try fm.attributesOfItem(atPath: previewPath.path)[.modificationDate] as? Date, previewMtime)
    try fm.removeItem(at: previewPath)
    let regeneratedResult = await loader.loadDisplayPreview(for: AssetRef(url: raw))
    let regenerated = try XCTUnwrap(regeneratedResult)
    XCTAssertEqual(try decodedPixels(regenerated), try decodedPixels(previewExpected))
    XCTAssertEqual(try Data(contentsOf: raw), original)
    XCTAssertEqual(try Data(contentsOf: SidecarPath.sidecarURL(for: raw)), xml)

    // An independent native render with no XMP must be visibly different
    // in pixel values, so this assertion cannot pass with camera/default pixels.
    let unedited = try PipelineRenderer.render(rawPath: raw, quality: .preview)
    let edited = try PipelineRenderer.render(
      rawPath: raw, xmpPath: SidecarPath.sidecarURL(for: raw), quality: .preview)
    XCTAssertNotEqual(edited.pixels, unedited.pixels)
  }

  func testColdThumbnailDevelopAlsoWritesTheFreshDisplayPreview() async throws {
    let model = AdjustmentModel(exposure: -2, highlights: -65)
    try writeSidecar(model)
    let previewExpected = try expected(model, quality: ThumbnailLoader.displayPreviewAvifQuality)
    await ThumbnailDiskCache.shared.configure(folderURL: root)
    let loader = ThumbnailLoader()
    let thumb = await loader.load(for: raw)
    XCTAssertNotNil(thumb)

    let previewPath = MapleSidecarPaths.previewURL(for: raw)
    let appeared = await eventually {
      ThumbnailLoader.freshDisplayPreviewData(previewURL: previewPath, assetURL: raw) != nil
    }
    XCTAssertTrue(appeared, "the thumbnail's develop must leave a fresh display preview")
    let fresh = ThumbnailLoader.freshDisplayPreviewData(previewURL: previewPath, assetURL: raw)
    let written = try XCTUnwrap(fresh)
    XCTAssertEqual(try decodedPixels(written), try decodedPixels(previewExpected))
    let served = await loader.loadDisplayPreview(for: AssetRef(url: raw))
    XCTAssertEqual(served, written, "the display producer serves the file without developing")
  }

  func testColdDisplayPreviewDevelopAlsoWritesTheFreshGridThumbnail() async throws {
    let model = AdjustmentModel(exposure: -2, highlights: -65)
    try writeSidecar(model)
    let thumbExpected = try expected(model, quality: MapleThumbCacheKey.onShareThumbAVIFQuality)
    await ThumbnailDiskCache.shared.configure(folderURL: root)
    let loader = ThumbnailLoader()
    let preview = await loader.loadDisplayPreview(for: AssetRef(url: raw))
    XCTAssertNotNil(preview)

    let appeared = await eventually {
      await ThumbnailLoader.decodableCachedThumbnail(for: raw) != nil
    }
    XCTAssertTrue(appeared, "the preview's develop must leave a fresh grid thumbnail")
    let cached = await ThumbnailLoader.decodableCachedThumbnail(for: raw)
    let written = try XCTUnwrap(cached)
    XCTAssertEqual(try decodedPixels(written), try decodedPixels(thumbExpected))
    XCTAssertEqual(try Data(contentsOf: MapleSidecarPaths.thumbURL(for: raw)), written)
  }

  func testThumbnailDevelopKeepsAnAlreadyFreshDisplayPreview() async throws {
    try writeSidecar(AdjustmentModel(exposure: -2))
    await ThumbnailDiskCache.shared.configure(folderURL: root)
    let previewPath = MapleSidecarPaths.previewURL(for: raw)
    try fm.createDirectory(
      at: previewPath.deletingLastPathComponent(), withIntermediateDirectories: true)
    let loader = ThumbnailLoader()
    let first = await loader.loadDisplayPreview(for: AssetRef(url: raw))
    let existingPreview = try XCTUnwrap(first)
    let thumbSettled = await eventually {
      await ThumbnailLoader.decodableCachedThumbnail(for: raw) != nil
    }
    XCTAssertTrue(thumbSettled)
    await ThumbnailDiskCache.shared.removeThumbnail(for: raw)
    let mtime = try fm.attributesOfItem(atPath: previewPath.path)[.modificationDate] as? Date

    let thumb = await loader.load(for: raw)
    XCTAssertNotNil(thumb)
    XCTAssertEqual(try Data(contentsOf: previewPath), existingPreview)
    XCTAssertEqual(
      try fm.attributesOfItem(atPath: previewPath.path)[.modificationDate] as? Date, mtime)
  }

  func testDisplayPreviewDevelopKeepsAnAlreadyFreshGridThumbnail() async throws {
    try writeSidecar(AdjustmentModel(exposure: -2))
    await ThumbnailDiskCache.shared.configure(folderURL: root)
    let loader = ThumbnailLoader()
    let first = await loader.load(for: raw)
    let existingThumb = try XCTUnwrap(first)
    let previewURL = MapleSidecarPaths.previewURL(for: raw)
    let previewSettled = await eventually {
      ThumbnailLoader.freshDisplayPreviewData(previewURL: previewURL, assetURL: raw) != nil
    }
    XCTAssertTrue(previewSettled)
    try fm.removeItem(at: previewURL)
    LocalDerivativeSourceStamp.remove(previewURL)
    let thumbPath = MapleSidecarPaths.thumbURL(for: raw)
    let mtime = try fm.attributesOfItem(atPath: thumbPath.path)[.modificationDate] as? Date

    let preview = await loader.loadDisplayPreview(for: AssetRef(url: raw))
    XCTAssertNotNil(preview)
    XCTAssertEqual(try Data(contentsOf: thumbPath), existingThumb)
    XCTAssertEqual(
      try fm.attributesOfItem(atPath: thumbPath.path)[.modificationDate] as? Date, mtime)
  }

  func testKeepFreshLeavesACurrentPreviewAndPlainStoreReplacesIt() async throws {
    try writeSidecar(AdjustmentModel(exposure: -2))
    let signature = LocalDerivativeSourceStamp.signature(for: raw)
    let previewPath = MapleSidecarPaths.previewURL(for: raw)
    let store = DisplayPreviewStore.shared
    let first = try jpeg(red: 1)
    let second = try jpeg(red: 0.5)
    let third = try jpeg(red: 0)
    XCTAssertTrue(store.store(first, assetURL: raw, sourceSignature: signature, keepFresh: false))

    XCTAssertTrue(store.store(second, assetURL: raw, sourceSignature: signature, keepFresh: true))
    XCTAssertEqual(try Data(contentsOf: previewPath), first)

    XCTAssertTrue(store.store(third, assetURL: raw, sourceSignature: signature, keepFresh: false))
    XCTAssertEqual(try Data(contentsOf: previewPath), third)
  }

  private func jpeg(red: CGFloat) throws -> Data {
    let image = CIImage(color: CIColor(red: red, green: 0.2, blue: 0.3))
      .cropped(to: CGRect(x: 0, y: 0, width: 16, height: 12))
    return try XCTUnwrap(
      CIContext().jpegRepresentation(
        of: image, colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!))
  }

  func testKeepFreshWriteWaitingBehindAnotherWriterKeepsWhatItCommitted() async throws {
    try writeSidecar(AdjustmentModel(exposure: -2))
    let signature = LocalDerivativeSourceStamp.signature(for: raw)
    let previewPath = MapleSidecarPaths.previewURL(for: raw)
    let committed = try jpeg(red: 1)
    let sibling = try jpeg(red: 0)
    let siblingDone = DispatchSemaphore(value: 0)
    let writer = DisplayPreviewStore()
    writer.afterSourceCheck = { [raw = raw!] in
      Thread.detachNewThread {
        _ = DisplayPreviewStore().store(
          sibling, assetURL: raw, sourceSignature: signature, keepFresh: true)
        siblingDone.signal()
      }
      Thread.sleep(forTimeInterval: 0.15)
    }

    XCTAssertTrue(
      writer.store(committed, assetURL: raw, sourceSignature: signature, keepFresh: false))
    siblingDone.wait()

    XCTAssertEqual(try Data(contentsOf: previewPath), committed)
  }

  func testSiblingEncodesPastTheLimitAreDropped() {
    let limit = InFlightLimit(limit: 2)
    XCTAssertTrue(limit.tryEnter())
    XCTAssertTrue(limit.tryEnter())
    XCTAssertFalse(limit.tryEnter())
    limit.leave()
    XCTAssertTrue(limit.tryEnter())
  }

  func testStoreRejectsAWriteWhoseSourceChangedBeforeItLanded() async throws {
    try writeSidecar(AdjustmentModel(exposure: -2))
    let staleSignature = LocalDerivativeSourceStamp.signature(for: raw)
    try await Task.sleep(nanoseconds: 30_000_000)
    try writeSidecar(AdjustmentModel(exposure: 1, highlights: -40))

    let stored = DisplayPreviewStore.shared.store(
      Data("stale".utf8), assetURL: raw, sourceSignature: staleSignature, keepFresh: false)

    XCTAssertFalse(stored)
    XCTAssertFalse(fm.fileExists(atPath: MapleSidecarPaths.previewURL(for: raw).path))
  }

  func testSidecarChangingBetweenTheSourceCheckAndTheWriteLeavesNoStaleFile() async throws {
    try writeSidecar(AdjustmentModel(exposure: -2))
    let signature = LocalDerivativeSourceStamp.signature(for: raw)
    let previewURL = MapleSidecarPaths.previewURL(for: raw)
    let store = DisplayPreviewStore()
    store.afterSourceCheck = { [self] in
      Thread.sleep(forTimeInterval: 0.03)
      try? writeSidecar(AdjustmentModel(exposure: 1, highlights: -40))
    }

    let stored = store.store(
      Data("pixels of the old sidecar".utf8), assetURL: raw, sourceSignature: signature,
      keepFresh: false)

    XCTAssertFalse(stored)
    XCTAssertFalse(fm.fileExists(atPath: previewURL.path))
    XCTAssertNil(ThumbnailLoader.freshDisplayPreviewData(previewURL: previewURL, assetURL: raw))
  }

  func testEditorWriteArrivingBetweenAProducersCheckAndWriteIsNotOverwritten() async throws {
    let previewURL = MapleSidecarPaths.previewURL(for: raw)
    let editorBytes = Data("editor pixels of the new sidecar".utf8)
    for iteration in 0..<5 {
      try writeSidecar(AdjustmentModel(exposure: -2))
      let signature = LocalDerivativeSourceStamp.signature(for: raw)
      let store = DisplayPreviewStore()
      let editorDone = DispatchSemaphore(value: 0)
      store.afterSourceCheck = { [self] in
        Thread.sleep(forTimeInterval: 0.03)
        try? writeSidecar(AdjustmentModel(exposure: 1, highlights: -40))
        Thread.detachNewThread { [raw = raw!] in
          DisplayPreviewStore.shared.storeEditorPreview(
            editorBytes, previewURL: previewURL, assetURL: raw)
          editorDone.signal()
        }
        Thread.sleep(forTimeInterval: 0.15)
      }

      _ = store.store(
        Data("producer pixels of the old sidecar".utf8), assetURL: raw,
        sourceSignature: signature, keepFresh: false)
      editorDone.wait()

      XCTAssertEqual(try Data(contentsOf: previewURL), editorBytes, "iteration \(iteration)")
      XCTAssertTrue(LocalDerivativeSourceStamp.isFresh(previewURL, for: raw))
      try fm.removeItem(at: previewURL)
      LocalDerivativeSourceStamp.remove(previewURL)
    }
  }

  func testTwoWritersForTheCurrentSourceLeaveOneCompleteFileUnderItsStamp() async throws {
    try writeSidecar(AdjustmentModel(exposure: 1))
    let signature = LocalDerivativeSourceStamp.signature(for: raw)
    let previewURL = MapleSidecarPaths.previewURL(for: raw)
    let editor = LocalDisplayPreviewSink(previewURL: previewURL, assetURL: raw)
    let producerBytes = Data(repeating: 1, count: 200_000)
    let editorBytes = Data(repeating: 2, count: 200_000)
    for _ in 0..<40 {
      await withTaskGroup(of: Void.self) { group in
        group.addTask { [raw = raw!] in
          _ = DisplayPreviewStore.shared.store(
            producerBytes, assetURL: raw, sourceSignature: signature, keepFresh: false)
        }
        group.addTask { await editor.write(editorBytes) }
      }
      let written = try Data(contentsOf: previewURL)
      XCTAssertTrue(written == producerBytes || written == editorBytes)
      XCTAssertTrue(LocalDerivativeSourceStamp.isFresh(previewURL, signature: signature))
    }
  }

  func testSiblingBitmapIsDownscaledToItsTargetSoTheFullBufferCanBeReleased() throws {
    let image = MapleImageData(
      width: 6_000, height: 4_000, pixels: Data(count: 6_000 * 4_000 * 3))
    let bitmap = try XCTUnwrap(ThumbnailLoader.downscaledBitmap(of: image, to: .gridThumbnail))
    XCTAssertEqual(
      max(bitmap.image.width, bitmap.image.height), Int(DerivativeTarget.gridThumbnail.longEdge))
    let preview = try XCTUnwrap(ThumbnailLoader.downscaledBitmap(of: image, to: .displayPreview))
    XCTAssertEqual(
      max(preview.image.width, preview.image.height), Int(DerivativeTarget.displayPreview.longEdge))
    XCTAssertNotNil(bitmap.encode())
  }

  func testBothProducersAtOnceLeaveEveryFileMatchingItsStamp() async throws {
    let model = AdjustmentModel(exposure: -2, highlights: -65)
    try writeSidecar(model)
    let thumbExpected = try expected(model, quality: MapleThumbCacheKey.onShareThumbAVIFQuality)
    let previewExpected = try expected(model, quality: ThumbnailLoader.displayPreviewAvifQuality)
    await ThumbnailDiskCache.shared.configure(folderURL: root)
    let loader = ThumbnailLoader()

    async let thumb = loader.load(for: raw)
    async let preview = loader.loadDisplayPreview(for: AssetRef(url: raw))
    let (thumbData, previewData) = await (thumb, preview)

    XCTAssertNotNil(thumbData)
    XCTAssertNotNil(previewData)
    let thumbPath = MapleSidecarPaths.thumbURL(for: raw)
    let previewPath = MapleSidecarPaths.previewURL(for: raw)
    let settled = await eventually {
      LocalDerivativeSourceStamp.isFresh(thumbPath, for: raw)
        && LocalDerivativeSourceStamp.isFresh(previewPath, for: raw)
    }
    XCTAssertTrue(settled)
    XCTAssertEqual(
      try decodedPixels(Data(contentsOf: thumbPath)), try decodedPixels(thumbExpected))
    XCTAssertEqual(
      try decodedPixels(Data(contentsOf: previewPath)), try decodedPixels(previewExpected))
  }

  func testSelectedFilmLookIsAppliedDuringColdRegeneration() throws {
    let model = AdjustmentModel(exposure: -1, filmLook: "test_lut", filmStrength: 100)
    try writeSidecar(model)
    let result = try XCTUnwrap(
      ThumbnailLoader.renderRawSidecar(
        at: raw,
        targetLongEdge: 512, quality: 0.55, filmBundle: .module)?.data)
    XCTAssertEqual(
      try decodedPixels(result), try decodedPixels(expected(model, quality: 0.55, film: true)))
    XCTAssertNotEqual(try decodedPixels(result), try decodedPixels(expected(model, quality: 0.55)))
  }

  func testMalformedAndUnreadableSidecarsNeverPublishCameraOriginals() async throws {
    await ThumbnailDiskCache.shared.configure(folderURL: root)
    for unreadable in [false, true] {
      let sidecar = SidecarPath.sidecarURL(for: raw)
      if unreadable {
        try fm.removeItem(at: sidecar)
        try fm.createDirectory(at: sidecar, withIntermediateDirectories: true)
      } else {
        try Data("<x:xmpmeta><rdf:RDF>".utf8).write(to: sidecar)
      }
      let loader = ThumbnailLoader()
      let thumb = await loader.load(for: raw)
      let preview = await loader.loadDisplayPreview(for: AssetRef(url: raw))
      XCTAssertNil(thumb)
      XCTAssertNil(preview)
      XCTAssertFalse(fm.fileExists(atPath: MapleSidecarPaths.thumbURL(for: raw).path))
      XCTAssertFalse(fm.fileExists(atPath: MapleSidecarPaths.previewURL(for: raw).path))
    }
  }

  func testMissingSidecarKeepsTheEmbeddedPathAvailableAndFailedRawDevelopThrows() throws {
    XCTAssertNil(
      try ThumbnailLoader.renderRawSidecar(at: raw, targetLongEdge: 512, quality: 0.55))
    try writeSidecar(AdjustmentModel(exposure: -1))
    try Data("invalid RAW".utf8).write(to: raw)
    XCTAssertThrowsError(
      try ThumbnailLoader.renderRawSidecar(at: raw, targetLongEdge: 512, quality: 0.55))
  }
}

final class ThumbnailLoaderRawCameraTierTests: XCTestCase {
  func testCameraRawRegenerationUsesTheSharedThumbnailAndDisplayTierSizes() async throws {
    guard let camera = rawDerivativeFixture("test-fixtures/raws/test_0017.dng") else {
      throw XCTSkip(
        "Camera RAW fixture unavailable; committed sensor fixture still covers XMP pixels")
    }
    let fm = FileManager.default
    let root = fm.temporaryDirectory.appendingPathComponent("raw-camera-tier-\(UUID())")
    try fm.createDirectory(at: root, withIntermediateDirectories: true)
    defer { try? fm.removeItem(at: root) }
    let raw = root.appendingPathComponent("photo-\(UUID()).dng")
    try fm.copyItem(at: camera, to: raw)
    let xml = XMPSerializer.serialize(
      model: AdjustmentModel(exposure: -1, highlights: -65), culling: CullingState())
    try Data(xml.utf8).write(to: SidecarPath.sidecarURL(for: raw))
    await ThumbnailDiskCache.shared.configure(folderURL: root)
    let loader = ThumbnailLoader()
    let thumbnailResult = await loader.load(for: raw)
    let thumbnail = try XCTUnwrap(thumbnailResult)
    let thumbImage = try XCTUnwrap(CIImage(data: thumbnail))
    XCTAssertEqual(max(thumbImage.extent.width, thumbImage.extent.height), 512)
    let previewResult = await loader.loadDisplayPreview(for: AssetRef(url: raw))
    let preview = try XCTUnwrap(previewResult)
    let previewImage = try XCTUnwrap(CIImage(data: preview))
    XCTAssertEqual(max(previewImage.extent.width, previewImage.extent.height), 1280)
  }

}

// CI stages the committed sensor fixture beside Packages, while a checkout
// keeps it at the repository root. Locate the same real file in either layout.
private func rawDerivativeFixture(_ relativePath: String) -> URL? {
  var directory = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
  while directory.path != "/" {
    let candidate = directory.appendingPathComponent(relativePath)
    if FileManager.default.fileExists(atPath: candidate.path) { return candidate }
    directory.deleteLastPathComponent()
  }
  return nil
}
