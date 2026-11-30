// EditSession+RenderHelpers.swift — Render helpers extracted to satisfy file budget.
//

import CoreImage
import Foundation

@MainActor
extension EditSession {
  /// Schedule a fast-phase render WITHOUT going through `openAssetPipelineAsync`.
  /// Reuses the decoded buffer cache; just kicks `decodeAndRender(.fast)` so
  /// the next `presentViaGpuLive` runs against the current model.
  ///
  /// Surfaced for `GpuLiveCanvasController.layoutAndPresent` to call after
  /// `driver.register(layer:)` fires: in a cold-open with no `nativeImageSize`
  /// seed (cloud-loaded asset, sourceless PhotoKit, etc.), the canvas can't
  /// mount until the decode publishes a buffer extent. The cold-open's first
  /// render then publishes via the CPU path (because `hasLayer` was false at
  /// that moment) — `ensureRenderStarted`'s `renderedPreview == nil` guard
  /// then short-circuits any follow-up render, so the chip stays on CPU until
  /// the user drags a slider. This method is the canvas controller's "I just
  /// registered, please re-render" hook: cheap (no decode), bypasses the
  /// preview-set guard. (#1362 follow-up — caught on iPad with self-hosted
  /// cloud assets where the bytes download adds seconds to canvas-mount.)
  ///
  /// #2064: does NOT cancel a render that's already in flight. A render
  /// that started before the layer registered still re-reads
  /// `driver.hasLayer` live at present time (`presentViaGpuLive`), so in
  /// the common case it picks up the layer we just registered on its own
  /// — cancelling it here would only discard that work and immediately
  /// redo an identical pass. Instead, wait for it to settle and re-check:
  /// if the GPU still hasn't presented (the narrow race where that
  /// render's own `hasLayer` check ran BEFORE this registration, and it
  /// already committed to the CPU path), fall through to the original
  /// unconditional kick — the mount is never silently dropped, only
  /// deferred behind whatever render was already running.
  public func kickRenderAfterGpuCanvasMount() {
    guard gpuLiveDriver?.hasLayer == true, !gpuFramePresented else { return }
    let actor = renderActor
    Task { @MainActor [weak self] in
      guard let self else { return }
      await actor.awaitCurrentRenderIfInFlight()
      guard self.gpuLiveDriver?.hasLayer == true, !self.gpuFramePresented else { return }
      self._scheduleRender(phase: .fast)
    }
  }

  /// Re-present the current model after the scene returns to `.active`
  /// (#1769, iOS). Metal discards presents issued while the app is
  /// backgrounded, and CoreAnimation may hand back a stale/partial drawable
  /// on reactivation — nothing else in the pipeline repaints when the MODEL
  /// hasn't changed, so a canvas backgrounded mid-present could stay torn
  /// indefinitely. One cheap fast-phase pass (cached decode → GPU present)
  /// puts a whole frame back on glass. No-op when the GPU path isn't active
  /// (the CPU `renderedPreview` is a plain SwiftUI image — reactivation
  /// re-composites it for free).
  public func representOnForeground() {
    guard GpuLiveFlag.isEnabled,
      gpuLiveDriver?.hasLayer == true,
      gpuFramePresented,
      !gpuPresentFailed
    else { return }
    _scheduleRender(phase: .fast)
  }

  /// Force a full-resolution render immediately (useful before export).
  public func renderFull() async {
    renderRequested = true
    // Bypass the scheduler — caller wants the work to land before
    // returning. Take a fresh generation so the gen-check inside
    // `decodeAndRender` lines up against the live counter.
    let gen = await renderActor.currentGeneration()
    await decodeAndRender(targetSize: nil, phase: .refine, gen: gen)
  }

  /// Bake the current model against a fresh full-quality decode for export.
  /// `primaries` is the export format's encode (`ExportFileFormat.encodePrimaries`);
  /// `nil` follows the canvas setting.
  public func renderForExport(
    sizeOption: ExportSizeOption = .full, primaries: CanvasColorSpace? = nil
  ) async throws -> CIImage {
    let exportIsRaw = try await renderActor.isRawForExport(asset)
    let exportModel = try await resolvedForOutput(model, isRawOverride: exportIsRaw)
    let isFast = sizeOption == .fast
    let qualityOverride: PipelineRenderer.Quality? = isFast ? .preview : nil
    let targetSize: CGSize? = {
      guard isFast else { return nil }
      let rawTarget =
        fastTargetSize
        ?? (nativeImageSize != .zero
          ? CanvasMath(
            viewportPx: CGSize(width: 1920, height: 1080), nativeImageSize: nativeImageSize,
            pixelScale: 0
          ).fastTargetSize : nil)
      let maxEdge = max(rawTarget?.width ?? 0, rawTarget?.height ?? 0)
      let resolvedEdge = maxEdge > 0 ? maxEdge : 2040
      return CGSize(width: resolvedEdge, height: resolvedEdge)
    }()

    // Film look (epic #2683, Task 10): a RAW asset with a resolved look
    // routes through `maple_render_file_with_film` instead of the plain
    // CIImage graph below — see `EditSession+FilmExport.swift` for why.
    // Returns `nil` (falls through) for every other case: no look,
    // non-RAW, sourceless, or an FFI render failure.
    if !isFast, exportIsRaw, let filmExport = try await renderExportWithFilmLook() {
      return filmExport
    }
    // Resolve the look BEFORE the render (#3190 review follow-up): a
    // non-RAW export with an active look must pin `renderForExport`'s
    // encode to sRGB, matching the interactive CPU fallback's rule
    // (`EditSession+Render.swift`) — the `FilmLookCube` lattice is
    // baked in sRGB, so handing it P3-gamma bytes (canvas set to
    // Display P3) would misinterpret them as sRGB-gamma. `filmLattice`
    // is resolved once here and reused for both the pin decision and
    // the actual `apply` below.
    let filmLattice = filmLutStore.lattice(for: exportModel.filmLook)
    let filmActive = filmLattice != nil && exportModel.filmStrength > 0
    // The export decode's own creative stage rides processSceneLinear(wbFrame:).
    let image = try await renderActor.renderForExport(
      asset: asset, model: exportModel, asShot: wbDeltaAnchor,
      targetSize: targetSize,
      qualityOverride: qualityOverride,
      targetPrimariesOverride: filmActive ? .srgb : primaries
    )
    // Non-RAW (and fast RAW) film-look export (#2713): the CIImage-graph
    // path above has no FFI film-look stage (`maple_render_file_with_film`
    // is full-RAW only), so apply `FilmLookCube` directly on the
    // display-encoded CIImage result.
    let developed =
      (!isFast && exportIsRaw)
      ? image
      : FilmLookCube.apply(
        to: image, lattice: filmLattice, strengthPct: exportModel.filmStrength)
    // Scene-linear renders return the full oriented frame. The live canvas
    // crops separately; export must do the same, even while the crop tool
    // is armed. The full RAW film path above already crops in Rust (#3357).
    return CropImageStage.apply(
      exportModel.crop, to: developed, nativeSize: developed.extent.size)
  }

  /// Auto Profile (#812) — resolve (and cache) the per-image display-space
  /// CIColorCube for a CPU-path render. In `decodeAndRender`, call only from
  /// the CPU-fallback branches (after `presentViaGpuLive` has declined the
  /// frame): the fit is a cold JPEG-extract + develop the first time per
  /// image (seconds + a multi-GB develop transient on a 100MP RAW), and
  /// when the GPU live present handles the frame it does its own fit —
  /// computing this before attempting the present burns that cost on a
  /// result the GPU path never uses (#2034). `AutoProfileLUT` caches the
  /// baked cube keyed on URL+mtime+quality so slider ticks reuse it, and its
  /// status is the core's actual fit outcome (#5458). The editor decode path develops at `.preview` (RenderActor's sharedDecode +
  /// decodeSceneLinear* default to `.preview`), so the curve is fit at
  /// `.preview` to match the displayed buffer (#844).
  package func autoProfileLUTForCPURender(asset: AssetRef, model m: AdjustmentModel) async
    -> AutoProfileLUT.Resolution
  {
    guard asset.isRaw, m.profile == .auto,
      let url = try? await renderActor.rawRenderSource.url(for: asset)
    else { return AutoProfileLUT.Resolution(filter: nil, status: .unavailable) }
    let scope = asset.scopeParentURL ?? url.deletingLastPathComponent()
    let accessing = scope.startAccessingSecurityScopedResource()
    defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
    return await AutoProfileLUT.shared.resolve(forRawAt: url, profile: m.profile, quality: .preview)
  }
}
