// EditSession+Hydration.swift — cold-open / sidecar-load layer.
//
// Split from EditSession.swift (issue #120). Owns the path from "the user
// just opened an asset" through "the canvas has pixels":
//   • XMP sidecar load + as-shot WB seed
//   • Embedded JPEG / disk-cached preview seeding
//
// Native image size discovery + decoded-extent → native-canvas
// normalisation moved to `EditSession+NativeSizeDiscovery.swift`
// (file-size budget, #2041).
//
// EditSession itself stays focused on live working state; this file
// orchestrates how that state gets populated on first open.

import CoreImage
import Foundation
import ImageIO

@MainActor
extension EditSession {
  // Browse can realize dozens of tiles at once. RAW metadata reads share a
  // small background budget instead of spawning one user-initiated reader per
  // cell and competing with scrolling and thumbnail decode.
  private static let metadataReadSlots = BoundedAsyncSemaphore(value: 2)

  // MARK: - Sidecar / model hydration

  /// Load model + culling from disk; call once after init.
  ///
  /// Flow:
  ///   1. Read a RAW's as-shot WB off MainActor (metadata only).
  ///   2. Try to load the XMP sidecar.
  ///   3. If the sidecar exists, trust its values (user edits).
  ///   4. If no sidecar, seed `temperature` + `tint` from the as-shot WB
  ///      so the slider defaults to what the camera was metered at.
  ///
  /// Hydration is silent for sessions pre-created by the browse grid; a
  /// render is scheduled only if the editor has already requested pixels.
  public func loadSidecar() async {
    guard !hasLoadedSidecar else { return }
    // Asset/profile changes own Auto-fit invalidation. Unchanged hydration
    // schedules no replacement frame, so it must retain the achieved outcome.
    let startingTransaction = transactions.nextID
    // (1) As-shot white balance — needed by Browse so the WB chip
    // shows the correct value without opening the editor. CIRAWFilter
    // metadata reads still perform source I/O, so use a detached task.
    //
    // `seedNativeImageSizeFromMetadata` is intentionally deferred
    // to `ensureRenderStarted()`. Reading the canonical sensor dims
    // builds a `CIRAWFilter` per asset; running it for every
    // session in the browse grid trips a long stall on iPad with
    // many fixtures. Native dims are only consumed by the canvas
    // (frame, fit math), so the read can wait until the user
    // actually opens the asset.
    if !asset.isRaw {
      // White balance is baked in, so the sliders rest at the default pair.
      // `CIRAWFilter` answers 5000 K / +9.6 for any such file (#6882).
      asShotCCT = AdjustmentModel.default.temperature
      asShotTint = AdjustmentModel.default.tint
    } else if let url = asset.primaryURL {
      let scope = asset.scopeParentURL ?? url.deletingLastPathComponent()
      let metadataTask = Task.detached(priority: .utility) { () -> ImageMetadataReader.AsShotWB? in
        do { try await Self.metadataReadSlots.acquire() } catch { return nil }
        let accessing = scope.startAccessingSecurityScopedResource()
        defer { if accessing { scope.stopAccessingSecurityScopedResource() } }
        let result = autoreleasepool { ImageMetadataReader.readAsShotWB(from: url) }
        await Self.metadataReadSlots.release()
        return result
      }
      let asShot = await withTaskCancellationHandler {
        await metadataTask.value
      } onCancel: {
        metadataTask.cancel()
      }
      guard !Task.isCancelled else { return }
      if let asShot {
        self.asShotCCT = asShot.temperature
        self.asShotTint = asShot.tint
      }
    }

    guard !Task.isCancelled else { return }

    // (2) XMP sidecar — absent for fresh images. The store reports
    // its own presence so we don't second-guess via FileManager, which
    // cannot see a sidecar held by SMB or PhotoKit.
    var loadedModel: AdjustmentModel? = nil
    var loadedCulling: CullingState? = nil
    if let store = sidecarStore {
      do {
        if let (m, c) = try await Self.readSidecar(from: store) {
          loadedModel = await Self.authoredModel(m, from: store)
          loadedCulling = c
        }
      } catch {
        // A failed remote read is not an absent sidecar (#3357). Nothing is
        // persisted until a later load succeeds (#4708) — unless an
        // overlapping load already did, in which case this failure is stale.
        // A load abandoned by its own caller is not a failure either; the
        // next load retries it.
        guard !hasLoadedSidecar, !Task.isCancelled else { return }
        sidecarError = error
        sidecarLoadFailed = true
        return
      }
    }

    // A concurrent load (e.g. a confirmed batch paste) already owns the state.
    guard !hasLoadedSidecar else { return }

    // (3/4) Build the initial model. As-shot seeding only applies when
    // no sidecar was loaded — once the user has saved edits, their
    // stored temperature wins.
    let seeded = Self.initialModel(
      loadedModel: loadedModel,
      asShotCCT: asShotCCT,
      asShotTint: asShotTint
    )
    // Bitmap masks come back from XMP with `rasterId: 0` — register
    // their rasters before the model lands, so `originalModel` and
    // `model` agree (#3366). Awaited outside the hydration window on
    // purpose: this can run Vision on a cache miss.
    let wbResolved: AdjustmentModel
    do {
      wbResolved = try await resolvingImportedWhiteBalanceForDisplay(seeded)
      partialWhiteBalanceImportError = nil
    } catch {
      guard !Task.isCancelled else { return }
      partialWhiteBalanceImportError = error
      renderError = error
      // Preserve every parsed field for unrelated edits; block unresolved live pixels.
      wbResolved = seeded
    }
    let base = await rehydratedMaskRasters(in: wbResolved)
    let seededRasterIds = Set(
      seeded.localAdjustments.flatMap(\.mask.registeredRasterIds))
    let registeredRasterIds = Set(
      base.localAdjustments.flatMap(\.mask.registeredRasterIds)
    ).subtracting(seededRasterIds)
    guard !Task.isCancelled, !hasLoadedSidecar else {
      registeredRasterIds.forEach(MaskRasterRegistry.release)
      return
    }
    // Publish completion only once the fully restored model is ready. Batch
    // transfers that arrive during raster restoration must still be able to
    // hydrate the persisted fields they are not replacing.
    hasLoadedSidecar = true
    sidecarLoadFailed = false
    sidecarError = nil

    // The saved sidecar wins over anything edited before it loaded (#4708):
    // develop edits made on unloaded defaults are dropped with their undo
    // entries, while early culling changes merge field by field.
    if transactions.nextID != startingTransaction || !transactions.undoStack.isEmpty {
      transactions = EditTransactionRing(nextID: transactions.nextID &+ 1)
      lastCommittedTransaction = nil
    }
    let earlyCulling = queuedCullingPatch
    queuedCullingPatch = nil
    let savedCulling = loadedCulling ?? culling
    let previousModel = model
    isHydratingInitialState = true
    culling = earlyCulling?.applied(to: savedCulling) ?? savedCulling
    originalModel = base
    model = base
    isHydratingInitialState = false
    if earlyCulling != nil, culling != loadedCulling {
      scheduleSidecarUpdate(model: model, culling: culling)
    }

    // Record what a fresh (sidecar-less) model was seeded with — the
    // placeholder pair, or the defaults when no placeholder was
    // readable (bytes-backed RAWs have no URL for the ImageIO read).
    // `adoptDecodedWbFrame` re-seeds only while the model still sits
    // exactly at this pair; authored sidecar values ⇒ nil ⇒ never.
    wbSeedTemperature = loadedModel == nil ? base.temperature : nil
    wbSeedTint = loadedModel == nil ? base.tint : nil

    if renderRequested {
      // The editor appeared before the sidecar loaded (#5905): rebuild Undo now.
      restoreUndoHistory()
      if model != previousModel { _scheduleRender(phase: .fast) }
      if !isResolvingFirstFrame { resolveImportedAutoWhiteBalance() }
    }
  }

  /// A read cancelled by something other than this caller (a request
  /// cancelled under it) is retried once before it pauses editing.
  private static func readSidecar(from store: any SidecarStoreProtocol) async throws
    -> (AdjustmentModel, CullingState)?
  {
    do {
      return try await store.loadIfPresent()
    } catch let error where error.isCancellation && !Task.isCancelled {
      return try await store.loadIfPresent()
    }
  }

  static func initialModel(
    loadedModel: AdjustmentModel?,
    asShotCCT: Double?,
    asShotTint: Double?
  ) -> AdjustmentModel {
    // Push asShotCCT/asShotTint into the model when there's no XMP
    // sidecar so the slider DISPLAYS the camera's WB (matches the reference
    // renderer's "As Shot" semantic — slider shows the as-shot CCT). Once the
    // user has saved edits, the stored temperature wins.
    //
    // This pairs with `ImageEditPipeline.processSceneLinear`'s
    // decodedTemp/decodedTint computation: when there's no sidecar
    // those fall back to the same asShot CCT/tint, so the chain's
    // `apply_delta(live=asShotCCT, decoded=asShotCCT)` is identity
    // — slider shows asShotCCT, no shift applied. This is the
    // expected UX. (Removing the asShotCCT push here without
    // also fixing decodedTemp produced the "slider shows 6500" UX
    // regression user noticed; pushing it without fixing decodedTemp
    // produced the magenta cast.)
    var base = loadedModel ?? .default
    if loadedModel == nil,
      let cct = asShotCCT, let tint = asShotTint
    {
      base.temperature = cct
      base.tint = tint
    }
    return base
  }

  // MARK: - Decode-exported WB slider frame adoption (#1781)

  /// Adopt the decode-exported WB slider frame: the decode's numbers win
  /// over the `CIRAWFilter` pre-decode placeholder. Updates the session's
  /// as-shot estimate, and — when the model still sits at the recorded
  /// hydration seed (fresh open, WB untouched) — re-seeds the live model + the
  /// RESET baseline to the frame's as-shot pair, WITHOUT triggering the
  /// autosave (an untouched open must not manufacture a sidecar). A
  /// cheap fast re-render is scheduled instead so the canvas converges
  /// on the frame-correct rendering.
  ///
  /// Idempotent on the as-shot pair; a no-op for non-RAW assets. A capture
  /// decode with no slider frame (`RawlerFallback`, lossy LinearRaw) adopts
  /// (6500 K, 0): its creative stage applies the slider pair as an absolute
  /// post-DCP white balance, and that pair is the develop's identity.
  func adoptDecodedWbFrame(_ frame: WbSliderFrame?) {
    guard let frame, asset.isRaw, frame.isPresent || frame.creative != nil else { return }
    // Every decode carries its own creative stage; only the as-shot pair
    // drives adoption. A frameless (uncalibrated) decode has no as-shot pair
    // of its own, so the model and its seed stay as hydrated.
    let previous = wbSliderFrame
    wbSliderFrame = frame
    // A warm open has no first frame left to wait for (#4669).
    if !isResolvingFirstFrame { resolveImportedAutoWhiteBalance() }
    guard frame.isPresent else { return }
    let newCCT = Double(frame.sceneCCT)
    let newTint = Double(frame.asShotTint)
    let unchanged =
      previous.map {
        $0.isPresent && Double($0.sceneCCT) == newCCT && Double($0.asShotTint) == newTint
      } ?? false
    guard !unchanged else { return }
    let oldCCT = wbSeedTemperature
    let oldTint = wbSeedTint
    asShotCCT = newCCT
    asShotTint = newTint
    if model.partialWhiteBalance != nil || originalModel.partialWhiteBalance != nil {
      isHydratingInitialState = true
      model = model.hydratingPartialWhiteBalance(in: frame)
      originalModel = originalModel.hydratingPartialWhiteBalance(in: frame)
      isHydratingInitialState = false
      if renderRequested { _scheduleRender(phase: .fast) }
      return
    }
    // Re-seed only an untouched As-Shot model: both the live model and
    // the RESET baseline still sit exactly at the recorded hydration
    // seed (`wbSeedTemperature`/`wbSeedTint` — the placeholder pair, or
    // the defaults for bytes-backed RAWs with no readable placeholder).
    // A user WB move, or a sidecar carrying authored values (seed nil),
    // never matches and is left alone.
    let modelAtSeed =
      oldCCT != nil && oldTint != nil
      && model.temperature == oldCCT && model.tint == oldTint
      && originalModel.temperature == oldCCT && originalModel.tint == oldTint
    guard modelAtSeed else {
      editSessionLogger.notice(
        "WB frame adopted (asShot \(newCCT, format: .fixed(precision: 0))K/\(newTint, format: .fixed(precision: 1))); model not at placeholder — sliders left alone"
      )
      if renderRequested { _scheduleRender(phase: .fast) }
      return
    }
    isHydratingInitialState = true
    model.temperature = newCCT
    model.tint = newTint
    originalModel.temperature = newCCT
    originalModel.tint = newTint
    isHydratingInitialState = false
    // The frame's pair is the model's new "untouched" seed — a later
    // adoption (e.g. a re-decode) may re-seed again iff WB is still
    // sitting here.
    wbSeedTemperature = newCCT
    wbSeedTint = newTint
    editSessionLogger.notice(
      "WB frame adopted — As-Shot re-seeded from \(oldCCT ?? 0, format: .fixed(precision: 0))K/\(oldTint ?? 0, format: .fixed(precision: 1)) to \(newCCT, format: .fixed(precision: 0))K/\(newTint, format: .fixed(precision: 1))"
    )
    if renderRequested { _scheduleRender(phase: .fast) }
  }

  // MARK: - Cold-open orchestration

  /// Kick off a render for the current model. Views call this in `.task`
  /// when they become the active editor so the first frame doesn't wait
  /// on a slider move. Cheap to call redundantly — reuses the decoded
  /// cache when present.
  ///
  /// Perf: on a fresh asset the Rust decode path can take several seconds
  /// for a big RAW (CR2 / NEF at 50+ MP). To keep the editor responsive we
  /// read the file's embedded JPEG preview via ImageIO first (~50 ms) and
  /// publish it as `renderedPreview`, then let the real develop replace it
  /// when it lands. The preview never sticks once a Maple render is in
  /// `decodedImage` — the guard above returns early on revisit.
  public func ensureRenderStarted() {
    renderRequested = true
    restoreUndoHistory()
    // URL-backed metadata can block on RAW parsing or File Provider I/O
    // too. Start it asynchronously for every source so click handling and
    // the immediate thumbnail paint never wait for that work.
    if nativeImageSize == .zero, nativeSizeTask == nil {
      let seedAsset = asset
      Task { @MainActor [weak self] in
        guard let self else { return }
        await self.seedNativeImageSizeFromMetadataAsync(seedAsset)
        // Native dimensions mount the canvas layer. Re-present the shared
        // decode after layout can register it; no new RAW fetch is needed.
        if self.asset.id == seedAsset.id, self.nativeImageSize != .zero {
          self._scheduleRender(phase: .fast)
        }
      }
    }
    // `EditSession.asset` is `let`, so once a preview lands for this
    // session it's guaranteed to be for `self.asset`. The decoded-
    // image cache now lives on `renderActor` (issue #194 slice 2);
    // the cheap MainActor check here is just "have we already
    // published anything?". The hard "do we need a real decode?"
    // check is the snapshot-fetch inside `openAssetPipelineAsync`.
    guard renderedPreview == nil else { return }
    // Fastest possible seed (#2040): the browse grid already holds a
    // decoded thumbnail of this exact asset in `ThumbnailDiskCache`'s
    // sync-peek NSCache — synchronous, no disk I/O, no actor hop. Publish
    // it before any of the async cold-open work below even starts so the
    // GPU canvas's CPU backdrop (`showCpuBackdrop` in
    // `EditorView+Canvas.swift`) has real pixels instead of the blank
    // placeholder for the ~50–1000+ms until the first present. Placed
    // AFTER the guard above so it only ever runs against a `nil`
    // `renderedPreview` — never overwrites a richer seed.
    seedFromThumbnailIfAvailable()
    editSessionSignposter.emitEvent("open")
    // Paint a cached/embedded still while the real scene-linear decode
    // prepares the interactive viewport. For RAW, a display-encoded seed
    // cannot satisfy the profile-keyed decode cache: first paint and first
    // interactive Auto-profile presentation are separate milestones.
    Task { @MainActor [weak self] in
      guard let self else { return }
      await self.openAssetPipelineAsync()
    }
  }

  /// Race the scene-linear decode against progressively richer display
  /// seeds. Seeds improve first paint; the genuine RAW decode and Auto fit
  /// must finish before the viewport can faithfully apply develop sliders.
  func openAssetPipelineAsync() async {
    // Re-entrancy guard: `ensureRenderStarted()` fires from several sites
    // (EditorView.task / GpuLiveCanvasView layout). A second concurrent
    // cold-open run would double-decode AND could clear the indicator
    // flag while the first decode is still in flight. The MainActor
    // serializes this synchronous prefix, so check-then-set is atomic.
    // #1201 review.
    guard !isFullQualityDecoding else { return }
    // The full-quality decode is now in flight; the loading indicator stays
    // up until it lands (not just until the sub-second preview presents).
    // `defer` so the flag never sticks if this later grows early-returns or
    // becomes cancellation-aware. #1201
    isFullQualityDecoding = true
    defer { isFullQualityDecoding = false }
    // Held one render step LONGER than `isFullQualityDecoding`: the indicator
    // stays up until the first render AFTER the decode actually publishes a
    // full-quality frame (cleared in `decodeAndRender`), not merely until the
    // decode call returns. No `defer` — clearing is the render's job, and a
    // new image is a new session, so it can't leak across opens. #1201
    isResolvingFirstFrame = true
    editSessionLogger.notice(
      "loading indicator SHOWN — cold-open decode+render in flight for \(self.asset.id, privacy: .public)"
    )

    // FileProvider materialization tracking — drives the download overlay
    // for assets that iOS/macOS lazy-materialize (Files-app sidebar / iCloud
    // Drive). No-op for plain local files (observer returns immediately).
    if let url = asset.primaryURL,
      let downloadProgress,
      deepZoomState.fileProviderObserver == nil
    {
      let observer = FileProviderDownloadObserver()
      deepZoomState.fileProviderObserver = observer
      Task { @MainActor in
        await observer.start(url: url, progress: downloadProgress)
      }
    }

    let openedAsset = self.asset

    // Kick the background Rust decode early — it's the slowest,
    // latency-hiding it behind the preview paths matters most. The
    // actor writes its cache fields on completion via the
    // `sharedDecode` tail; we re-kick the fast render so the
    // scheduler picks up the new cache on its next snapshot.
    let actor = self.renderActor
    // #871: develop the pre-decode for the LIVE profile so its
    // auto_exposure-Off-when-Auto decision matches the buffer the Auto
    // cube will be applied over (and the decode cache keys on it).
    let openProfile = self.model.profile
    // #1387: mirror the LIVE autoExposure too — same staleness story.
    let openAutoExposure = self.model.autoExposure
    // #4961: the cold decode bakes the same key every render compares.
    let openLiveModel = decodeKey(self.renderModel)
    // Cold open is a display decode, not export prep. Always give the
    // shared decoder a bounded target: the physical viewport when mounted,
    // or the pipeline's ~2 MP fallback before layout. Omitting this target
    // selected the unsized Full/AMaZE path and eagerly allocated a complete
    // 100 MP RGBAf frame while the user was still at zoom-to-fit.
    let openTarget = ImageEditPipeline.decodeTarget(
      phase: .fast,
      targetSize: developTarget(for: fastTargetSize)
    )
    let rustTask: Task<Void, Never> = Task { [weak self] in
      _ = await actor.sharedDecode(
        asset: openedAsset,
        target: openTarget,
        profile: openProfile,
        autoExposure: openAutoExposure,
        liveModel: openLiveModel,
        normalize: { [weak self] image, asset in
          guard let self else { return image }
          return await MainActor.run {
            self.decodedForNativeCanvas(image, asset: asset)
          }
        }
      )
      guard let self else { return }
      if self.asset.id == openedAsset.id {
        self._scheduleRender(phase: .fast)
      }
    }

    // Try the disk cache first — it's the last-known-good develop
    // and lands in ~10 ms if present.
    let cachedHit = await mapleStageAsync("cached preview lookup") {
      await self.seedFromCachedPreview(for: openedAsset)
    }
    if cachedHit {
      self._scheduleRender(phase: .fast)
    }

    // .maple/previews baked preview (#1365) — instant cold-open for assets
    // with no embedded JPEG (panos). Tried after the rendered-preview cache
    // (the best, last-develop result) and before the embedded path.
    let sidecarHit = await mapleStageAsync("maple sidecar preview seed") {
      await self.seedFromMapleSidecarPreview(for: openedAsset)
    }
    if sidecarHit {
      self._scheduleRender(phase: .fast)
    }

    // Embedded JPEG — camera-baked first paint when no richer cache exists.
    // Its unknown RAW profile forces a genuine scene-linear decode before
    // edits are rendered; it never substitutes display pixels for sensor data.
    let embeddedHit = await mapleStageAsync("embedded preview seed") {
      await self.seedFromEmbeddedPreview(for: openedAsset)
    }
    if embeddedHit {
      self._scheduleRender(phase: .fast)
    }

    // Wait for the Rust task so this driver routine doesn't leave a
    // dangling reference. We already triggered the re-render above.
    // Full-quality decode landed — the `defer` above drops the loading
    // indicator on return (success or a nil/failed decode), so it never sticks.
    await rustTask.value
  }
}

// MARK: - Embedded preview reader (nonisolated)

extension EditSession {
  /// Read the render-time `.maple/previews/<filename>.avif` baked preview for
  /// an asset and decode it to a `CIImage`. Asset-relative (resolves next to
  /// the asset, e.g. a pano in `Panoramas/`). Returns nil when absent. (#1365,
  /// canonical scheme #2009.)
  ///
  /// **#1909 hardening.** This is invoked from `seedFromMapleSidecarPreview`'s
  /// `Task.detached` closure in `EditSession+PreviewSeeds.swift` — it runs on
  /// a libdispatch worker thread and its `CIImage` return value crosses back
  /// onto `@MainActor` through that `Task`'s `await`. #1909 is a
  /// timing-dependent `EXC_BAD_ACCESS` in `objc_release` →
  /// `__RELEASE_OBJECTS_IN_THE_ARRAY__` → `-[__NSArrayM dealloc]` →
  /// `AutoreleasePoolPage::releaseUntil`, seen on a libdispatch worker
  /// running a Swift Concurrency job with no Maple frames on the crashed
  /// thread (`.ips` signatures `Maple Exposure-2026-07-12-005424` /
  /// `…-015904`; 2/2 repro under `SliderMatrixUITests`). This file's
  /// nonisolated readers were the prime suspects the issue named. Two
  /// instrumented runs in this pass could not reproduce it, so this wrap
  /// is defensive hardening, not a proven fix: the explicit
  /// `autoreleasepool` forces any autoreleased object this call allocates
  /// (here: the `Data` read machinery and `CIImage(data:)`'s
  /// decode-context bookkeeping) to drain deterministically on THIS
  /// call's own pool frame, on the thread that created it — instead of
  /// deferring the drain to whatever frame libdispatch's worker-thread
  /// pool happens to close next, which can be a later, unrelated job if
  /// the thread is reused before the outer pool pops.
  nonisolated static func readMapleSidecarPreview(from url: URL) -> CIImage? {
    return autoreleasepool {
      guard
        LocalDerivativeSourceStamp.isFresh(
          MapleSidecarPaths.previewURL(for: url), for: url)
      else { return nil }
      guard
        let data = MapleSidecarPaths.readDerivative(
          at: MapleSidecarPaths.previewURL(for: url),
          legacy: MapleSidecarPaths.legacyPreviewURL(for: url))
      else { return nil }
      return CIImage(data: data)
    }
  }

  /// Extract the camera's embedded JPEG preview via ImageIO. Returns a
  /// CIImage at up to 2048 px long edge — enough to look sharp in the
  /// editor's viewport without paying full-resolution decode cost.
  ///
  /// **#1909 hardening.** Same executor hop and defensive rationale as
  /// `readMapleSidecarPreview` above — invoked from `seedFromEmbeddedPreview`'s
  /// `Task.detached` closure, and its `CIImage` return value crosses back to
  /// `@MainActor`. Of the two readers this is the likelier alloc site:
  /// `CGImageSourceCreateThumbnailAtIndex` walks and copies ImageIO's
  /// EXIF/TIFF/GPS property sub-dictionaries internally, which is exactly
  /// the kind of autoreleased `NSMutableArray`/dictionary churn the crash
  /// signature (`__RELEASE_OBJECTS_IN_THE_ARRAY__`) implicates. The explicit
  /// `autoreleasepool` scopes that churn to this call and drains it on the
  /// worker thread that created it, before the resulting `CGImage`/`CIImage`
  /// crosses the executor boundary. Not proven at the alloc site — see the
  /// note above; this downgrades #1909 to "hardened + monitoring" per its
  /// own DoD, not "fixed".
  nonisolated static func readEmbeddedPreview(from url: URL) -> CIImage? {
    return autoreleasepool {
      guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
      // `FromImageIfAbsent: false` means we only return the camera's
      // pre-baked preview. When a RAW has no embedded preview (rare, but
      // happens with ProRAW passthrough and some synthetic DNGs), ImageIO
      // would otherwise full-decode the Bayer data to synthesize one —
      // which defeats the whole point of this "fast" path. Returning nil
      // lets the caller fall through to the real Rust decode instead.
      let opts: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: false,
        kCGImageSourceCreateThumbnailFromImageIfAbsent: false,
        kCGImageSourceThumbnailMaxPixelSize: 2048,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceShouldCache: false,
      ]
      guard let cg = CGImageSourceCreateThumbnailAtIndex(src, 0, opts as CFDictionary) else {
        return nil
      }
      return CIImage(cgImage: cg)
    }
  }
}
