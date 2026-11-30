// RenderActor+Export.swift — full-resolution export render (slice 2).
//
// Full-quality decode and develop of an immutable export model. The session
// applies crop and optional non-RAW film before MapleExporter encodes it.
//
// Export is the one render path that genuinely wants a full-sensor decode —
// every interactive path decodes to a bounded display target (#785/#1637/
// #2058), so `renderForExport` is the sole remaining caller of the unsized
// `decodeSceneLinear` with the AMaZE flag gate (#940).

import CoreImage
import Foundation

extension RenderActor {
  // MARK: - Export (slice 2)

  /// The interactive decode sniffs extensionless PhotoKit bytes, but export
  /// has its own decode entry point. Use that same content classification so
  /// a JPEG whose display name is a PhotoKit identifier never reaches rawler.
  func isRawForExport(_ asset: AssetRef) async throws -> Bool {
    guard asset.primaryURL == nil, asset.hintExtension == nil,
      asset.explicitIsRaw == nil, let provider = asset.bytesProvider
    else { return asset.isRaw }
    if let resolved = resolvedIsRaw(for: asset.id) { return resolved }
    let bytes = try await provider()
    let resolved = AssetRef.detectIsRaw(bytes: bytes) ?? asset.isRaw
    recordResolvedIsRaw(asset.id, resolved)
    return resolved
  }

  public func renderForExport(
    asset: AssetRef,
    model: AdjustmentModel,
    asShot: ImageEditPipeline.AsShotWB?,
    targetSize: CGSize? = nil,
    qualityOverride: PipelineRenderer.Quality? = nil,
    // The export format's encode primaries (#4741), so an sRGB file from
    // a P3 canvas is gamut-compressed rather than clipped at the format
    // conversion. `EditSession.renderForExport()` forces `.srgb` when it
    // composites an sRGB-baked `FilmLookCube` on the result (#3190): a
    // non-RAW or fast RAW export with a look reaches here with `.srgb`, and
    // a full-size RAW export with a look takes `maple_render_file_with_film`.
    // `nil` follows the canvas setting.
    targetPrimariesOverride: CanvasColorSpace? = nil
  ) async throws -> CIImage {
    let pipeline = self.pipeline
    let m = model
    let isRaw = try await isRawForExport(asset)

    if !isRaw {
      let decoded: CIImage
      if targetSize != nil,
        decodedForAssetID == asset.id,
        let cached = decodedImage
      {
        decoded = cached
      } else {
        guard
          let freshlyDecoded = await pipeline.decodeSceneLinearNonRaw(
            asset: asset, targetSize: targetSize
          )
        else {
          throw RenderError.pipelineFailed
        }
        decoded = freshlyDecoded
      }
      return await Task.detached(priority: .userInitiated) {
        autoreleasepool {
          pipeline.processSceneLinearNonRaw(
            decoded: decoded, model: m, targetSize: targetSize,
            targetPrimariesOverride: targetPrimariesOverride
          )
        }
      }.value
    }

    let quality: PipelineRenderer.Quality =
      qualityOverride ?? (targetSize != nil ? .preview : (AmazeFlag.isEnabled ? .amaze : .full))

    let canReuseCachedDecode =
      targetSize != nil
      && decodedForAssetID == asset.id
      && decodedImage != nil
      && decodedProfile == m.profile
      && decodedAutoExposure == m.autoExposure
      && Self.exportCanReuse(cachedBakedModel: decodedBakedModel, live: m)

    let decodeResult: ImageEditPipeline.SceneLinearDecodeResult?
    if canReuseCachedDecode, let cached = decodedImage {
      decodeResult = ImageEditPipeline.SceneLinearDecodeResult(
        image: cached,
        noiseProfile: decodedNoiseProfile,
        iso: decodedISO,
        wbFrame: decodedWbFrame,
        aeGain: decodedAeGain,
        whitesAnchorEv: decodedWhitesAnchorEv, nrSamplingScale: decodedNrSamplingScale,
        nrGridOrigin: decodedNrGridOrigin,
        hasLensCorrections: decodedHasLensCorrections,
        lensCorrectionCaInert: decodedLensCorrectionCaInert,
        lensCorrectionDistortionInert: decodedLensCorrectionDistortionInert,
        cameraSupport: decodedCameraSupport
      )
    } else {
      // Export uses one immutable snapshot of the live edits, including
      // decode-baked fields. A remote or not-yet-saved sidecar must not
      // silently select defaults (#3357).
      let sidecar = FileManager.default.temporaryDirectory
        .appendingPathComponent("maple-export-\(UUID().uuidString).xmp")
      let xml = XMPSerializer.serialize(model: m, culling: CullingState())
      try xml.write(to: sidecar, atomically: true, encoding: .utf8)
      defer { try? FileManager.default.removeItem(at: sidecar) }
      if let targetSize {
        decodeResult = await pipeline.decodeSceneLinearSized(
          asset: asset, targetSize: targetSize, xmpPath: sidecar, quality: quality,
          profileOverride: isRaw ? m.profile : nil,
          autoExposureOverride: isRaw ? m.autoExposure : nil
        )
      } else {
        decodeResult = await pipeline.decodeSceneLinear(
          asset: asset, quality: quality, xmpPath: sidecar,
          profileOverride: isRaw ? m.profile : nil,
          autoExposureOverride: isRaw ? m.autoExposure : nil
        )
      }
    }
    guard let exportDecodeResult = decodeResult else {
      throw RenderError.pipelineFailed
    }
    let profileLUT: CIFilter?
    if m.profile == .auto {
      let url: URL
      if canReuseCachedDecode, let staged = await rawRenderSource.stagedURLIfAvailable(for: asset) {
        url = staged
      } else {
        url = try await rawRenderSource.url(for: asset)
      }
      let scope = asset.scopeParentURL ?? url.deletingLastPathComponent()
      let accessing = scope.startAccessingSecurityScopedResource()
      defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
      profileLUT = await AutoProfileLUT.shared.filter(
        forRawAt: url, profile: m.profile, quality: quality)
    } else {
      profileLUT = nil
    }
    let exportNoiseProfile = exportDecodeResult.noiseProfile
    let exportISO = exportDecodeResult.iso
    let exportWbFrame = exportDecodeResult.wbFrame
    let exportAnchor =
      exportWbFrame.flatMap { frame -> ImageEditPipeline.AsShotWB? in
        guard frame.isPresent else { return nil }
        return .init(temperature: Double(frame.sceneCCT), tint: Double(frame.asShotTint))
      }
      ?? (exportDecodeResult.cameraSupport?.resolution == .rawlerFallback
        ? .init(temperature: 6500.0, tint: 0.0)
        : asShot)
    return await Task.detached(priority: .userInitiated) {
      autoreleasepool {
        pipeline.processSceneLinear(
          decoded: exportDecodeResult.image,
          model: m,
          targetSize: targetSize,
          asShot: exportAnchor,
          decodedAtModel: m,
          profileLUT: profileLUT,
          noiseProfile: exportNoiseProfile,
          iso: exportISO,
          wbFrame: exportWbFrame, whitesAnchorEv: exportDecodeResult.whitesAnchorEv,
          nrSamplingScale: exportDecodeResult.nrSamplingScale,
          nrGridOrigin: exportDecodeResult.nrGridOrigin,
          targetPrimariesOverride: targetPrimariesOverride
        )
      }
    }.value
  }

  /// Full decode→develop→render of a RAW+XMP with a film-look lattice
  /// blended in (epic #2683, Task 10 / bugfix round 2). Wraps
  /// `PipelineRenderer.render(rawPath:xmpPath:quality:filmLut:)` —
  /// `maple_render_file_with_film` under the FFI — the same heavy,
  /// CPU-bound call the plain `renderForExport` above keeps off the main
  /// actor via `Task.detached`. This entry doesn't need the extra
  /// `Task.detached` hop: `PipelineRenderer` is a stateless `Sendable`
  /// struct around the FFI, and `RenderActor` is already a dedicated
  /// actor distinct from `@MainActor` — running the call directly inside
  /// this method keeps it off the main actor without adding a second
  /// concurrency domain to reason about.
  ///
  /// `EditSession.renderExportWithFilmLook()` keeps the `@MainActor`-side
  /// responsibilities (the applicability guard, flushing the pending
  /// sidecar write, resolving the lattice from `filmLutStore`) and awaits
  /// this method for the heavy render only.
  public func renderExportWithFilmLook(
    rawPath: URL,
    xmpPath: URL?,
    quality: PipelineRenderer.Quality,
    filmLut: (data: [Float], size: Int, key: UInt32)?
  ) throws -> MapleImageData {
    try PipelineRenderer.render(
      rawPath: rawPath,
      xmpPath: xmpPath,
      quality: quality,
      filmLut: filmLut
    )
  }
}
