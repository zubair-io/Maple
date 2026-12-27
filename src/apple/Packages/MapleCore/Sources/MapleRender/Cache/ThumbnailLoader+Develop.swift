import CoreImage
import Foundation

extension ThumbnailLoader {
  /// Rebuild a local bitmap derivative from a canonical XMP snapshot using
  /// the same non-RAW color chain, film look and crop as the editor export.
  /// A changed sidecar must never fall back to camera-original pixels.
  static func renderNonRawSidecarDerivative(
    at url: URL, targetLongEdge: CGFloat, quality: CGFloat,
    filmBundle: Bundle = .main
  ) async throws -> Data? {
    let sidecar = SidecarPath.sidecarURL(for: url)
    let xml: Data
    do {
      xml = try await FileReads.run(sidecar) { try Data(contentsOf: sidecar) }
    } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
      return nil
    }
    let (parsedModel, _) = try XMPParser.parse(data: xml)
    // Rating/flag saves seed as-shot WB without authoring a visual edit.
    // Preserve the camera fast path for those sidecars; a WB-only external
    // edit remains ambiguous until the XMP records an explicit edit intent.
    guard parsedModel.isVisuallyEditedBeyondWhiteBalance else { return nil }
    let resolved = try await ImportedWhiteBalanceResolver.resolve(
      asset: AssetRef(url: url), model: parsedModel, isRawOverride: false)
    let maskSession = await EditSession(asset: AssetRef(url: url))
    let model = await maskSession.rehydratedMaskRasters(in: resolved)
    let rasterIDs = Set(model.localAdjustments.flatMap(\.mask.registeredRasterIds))
    defer { rasterIDs.forEach(MaskRasterRegistry.release) }
    guard
      model.localAdjustments.allSatisfy({ layer in
        layer.mask.bitmapMasks.allSatisfy { $0.rasterId != 0 }
          && layer.mask.brushMasks.allSatisfy { $0.dabs.isEmpty || $0.rasterId != 0 }
      })
    else { throw RawSidecarDerivativeError.maskUnavailable }
    let crop = model.crop
    let fraction = min(crop.right - crop.left, crop.bottom - crop.top)
    let decodeEdge = min(4_096, targetLongEdge / CGFloat(max(fraction, 0.125)))
    let pipeline = ImageEditPipeline()
    // Read here, so that a file that never arrives holds no shared thread.
    let bytes = try await FileReads.run(url) { try Data(contentsOf: url) }
    let original = AssetRef(
      displayName: url.lastPathComponent, hintExtension: url.pathExtension, stableID: url.path,
      bytesProvider: { bytes })
    guard
      let decoded = await pipeline.decodeSceneLinearNonRaw(
        asset: original,
        targetSize: CGSize(width: decodeEdge, height: decodeEdge))
    else { throw RawSidecarDerivativeError.decodeFailed }

    let lattice = FilmLutStore(bundle: filmBundle).lattice(for: model.filmLook)
    let film = FilmLookCube(model: model, lattice: lattice)
    let processed = pipeline.processSceneLinearNonRaw(
      decoded: decoded, model: film.modelBeforeFilm,
      targetPrimariesOverride: film.active ? .srgb : nil)
    let developed = film.apply(to: processed)
    let cropped = CropImageStage.apply(crop, to: developed, nativeSize: decoded.extent.size)
    let edge = max(cropped.extent.width, cropped.extent.height)
    let scale = edge > targetLongEdge ? targetLongEdge / edge : 1
    let sized = cropped.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
    guard
      let data = ThumbnailEncoder.encode(
        sized, ctx: rawSidecarEncodeContext, quality: quality)
    else { throw RawSidecarDerivativeError.encodeFailed }
    return data
  }

  /// A missing sidecar keeps the embedded-preview path available. A present
  /// sidecar must validate and develop; errors never fall through to camera
  /// pixels. Runs inside the caller's detached decode-slot task (#3973).
  static func renderRawSidecar(
    at rawURL: URL, targetLongEdge: CGFloat, quality: CGFloat,
    sibling: DerivativeTarget? = nil,
    filmBundle: Bundle = .main
  ) throws -> RawSidecarRender? {
    let sidecarURL = SidecarPath.sidecarURL(for: rawURL)
    let xml: Data
    do {
      xml = try Data(contentsOf: sidecarURL)
    } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
      return nil
    }
    let (model, _) = try XMPParser.parse(data: xml)
    // Native parsing reads a path. Own the validated snapshot so an
    // overlapping autosave cannot replace it with an unchecked document.
    let snapshot = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-raw-derivative-\(UUID().uuidString).xmp")
    defer { try? FileManager.default.removeItem(at: snapshot) }
    try xml.write(to: snapshot, options: .atomic)
    // Resolve per task: FilmLutStore's one-entry cache is mutable and must
    // not be shared between concurrent thumbnail decodes.
    let film = FilmLutStore(bundle: filmBundle).lattice(for: model.filmLook)
    let image = try PipelineRenderer.render(
      rawPath: rawURL, xmpPath: snapshot, quality: .preview, filmLut: film)
    guard
      let data = encodeThumbnail(
        image, ctx: rawSidecarEncodeContext, targetLongEdge: targetLongEdge, quality: quality
      )
    else { throw RawSidecarDerivativeError.encodeFailed }
    return RawSidecarRender(
      data: data, sibling: sibling.flatMap { downscaledBitmap(of: image, to: $0) })
  }

  /// The other tier's pixels at their final size, so the full develop buffer can be
  /// released as soon as the lane is, and only this small bitmap waits for its encode.
  static func downscaledBitmap(of image: MapleImageData, to target: DerivativeTarget)
    -> SiblingBitmap?
  {
    guard
      let small = opaqueBitmap(of: image, ctx: rawSidecarEncodeContext, longEdge: target.longEdge)
    else { return nil }
    return SiblingBitmap(image: small, target: target)
  }

  private static func cgImage(from image: MapleImageData) -> CGImage? {
    guard image.pixels.count == image.width * image.height * 3 else { return nil }
    guard let provider = CGDataProvider(data: image.pixels as CFData) else { return nil }
    return CGImage(
      width: image.width, height: image.height,
      bitsPerComponent: 8, bitsPerPixel: 24,
      bytesPerRow: image.width * 3,
      space: CGColorSpace(name: CGColorSpace.sRGB)!,
      bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.none.rawValue),
      provider: provider,
      decode: nil,
      shouldInterpolate: true,
      intent: .defaultIntent)
  }

  private static let rawSidecarEncodeContext = CIContext()

  /// Downscale the pipeline-produced RGB buffer to the thumbnail long-edge
  /// and AVIF-encode at `ThumbnailEncoder.quality`.
  /// `targetLongEdge`/`quality` default to the local-grid contract (256px
  /// / `ThumbnailEncoder.quality`). The render-from-bytes fallback also
  /// calls this with the on-share contract's parameters
  /// (`MapleThumbCacheKey.onShareThumbLongEdgePx`/`onShareThumbAVIFQuality`,
  /// #2690) to produce a SEPARATE write-back candidate from the same
  /// already-decoded `image` — one RAW decode, two encodes, no second FFI
  /// call.
  static func encodeThumbnail(
    _ image: MapleImageData, ctx: CIContext,
    targetLongEdge: CGFloat = ThumbnailDiskCache.defaultThumbSize.width,
    quality: CGFloat = ThumbnailEncoder.quality
  ) -> Data? {
    guard let bitmap = opaqueBitmap(of: image, ctx: ctx, longEdge: targetLongEdge)
    else { return nil }
    return ThumbnailEncoder.encode(bitmap, quality: quality)
  }

  private static func opaqueBitmap(of image: MapleImageData, ctx: CIContext, longEdge: CGFloat)
    -> CGImage?
  {
    guard let full = cgImage(from: image) else { return nil }
    let sourceLongEdge = CGFloat(max(full.width, full.height))
    guard sourceLongEdge > longEdge else { return full }

    let source = CIImage(cgImage: full)
    let scale = longEdge / sourceLongEdge
    let transform = CGAffineTransform(scaleX: scale, y: scale)
    // Keep the previous integral bounds. Extend the photo's edge before
    // scaling so the last row or column samples the photo instead of clear.
    let bounds = source.extent.applying(transform).integral
    let scaled = source.clampedToExtent().transformed(by: transform)
    return ctx.createCGImage(scaled, from: bounds, format: .RGBX8, colorSpace: full.colorSpace)
  }
}

/// One develop's encode of the output the caller asked for, plus the other tier
/// as a small bitmap when the caller named it, so the second producer need not
/// develop again. The full develop buffer is not kept.
struct RawSidecarRender: Sendable {
  let data: Data
  let sibling: SiblingBitmap?
}

struct SiblingBitmap: @unchecked Sendable {
  let image: CGImage
  let target: DerivativeTarget

  func encode() -> Data? { ThumbnailEncoder.encode(image, quality: target.quality) }
}

struct DerivativeTarget: Sendable {
  let longEdge: CGFloat
  let quality: CGFloat

  static let gridThumbnail = DerivativeTarget(
    longEdge: CGFloat(MapleThumbCacheKey.onShareThumbLongEdgePx),
    quality: MapleThumbCacheKey.onShareThumbAVIFQuality)
  static let displayPreview = DerivativeTarget(
    longEdge: ThumbnailLoader.displayPreviewLongEdge,
    quality: ThumbnailLoader.displayPreviewAvifQuality)
}

private enum RawSidecarDerivativeError: Error {
  case decodeFailed
  case encodeFailed
  case maskUnavailable
}
