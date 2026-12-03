// EditSession+DisplayPreviewPersist.swift — persist the developed display
// preview on an idle debounce + on exit, never per slider tick (#2009).
//
// Policy (ticket #2009 §3): render-to-screen stays per-tick, but the canonical
// `<filename>.avif` preview is only WRITTEN when the user pauses (idle
// debounce) or leaves (close image / leave full-image / background). A slider
// drag settles into many 150 ms refine renders; encoding + writing a 1280 px
// AVIF on every one is wasted I/O the reader never benefits from — only the
// final state matters. The exit flush guarantees the last state always lands.
//
// The render-publish paths call `scheduleDisplayPreviewPersist(_:)` with the
// latest full-canvas frame; the app calls `persistDisplayPreviewOnExit()` when
// the editor tears down. Destination (local file vs. cloud `PUT`) is the
// session's `previewPersistence`; the encode + write run off the MainActor.

import CoreImage
import Foundation

@MainActor
extension EditSession {
  public var displayPreviewSink: (any DisplayPreviewSink)? {
    previewPersistence.sink
  }

  public func scheduleDisplayPreviewPersist(_ rendered: CIImage) {
    guard workflow.selectedVariantId == WorkflowContract.primaryVariantID else { return }
    if sidecarWritesDisabled {
      previewPersistence.stagePending(rendered)
      return
    }
    previewPersistence.schedule(rendered)
  }

  func flushDisplayPreviewPersist(expectedModel: AdjustmentModel? = nil) async {
    guard await cancelAndJoinDisplayPreviewPersist(expectedModel: expectedModel) else { return }
    let capturedModel = model
    await previewPersistence.persistPending {
      !self.sidecarWritesDisabled && self.model == capturedModel
    }
  }

  @discardableResult
  func cancelAndJoinDisplayPreviewPersist(expectedModel: AdjustmentModel? = nil) async -> Bool {
    guard !sidecarWritesDisabled else { return false }
    if let expectedModel, model != expectedModel { return false }
    await previewPersistence.cancelAndJoin()
    guard !sidecarWritesDisabled else { return false }
    if let expectedModel, model != expectedModel { return false }
    return true
  }

  /// Editor-exit entry point (close image / leave full-image / background).
  /// Handles both render paths:
  ///   • CPU path — every refine already captured a frame into
  ///     the persistence owner, so flushing persists the last one.
  ///   • GPU-live path — no CIImage is ever published (it presents straight
  ///     to the `CAMetalLayer`), so read the current frame back once and
  ///     persist that; this also refreshes the browse thumbnail (#1879).
  /// Whichever path ran, the other's branch is a cheap no-op.
  ///
  /// `async` + strong `self`: the caller (`Task { await session.persist… }`,
  /// with the app kept awake on iOS background) holds the session alive until
  /// the write lands. A fire-and-forget `Task { [weak self] … }` here would
  /// drop the final write if the session deallocated on teardown (jules
  /// review, #2009).
  public func persistDisplayPreviewOnExit() async {
    guard !sidecarWritesDisabled else { return }
    // A pair still being estimated lands (and re-renders) first: the final
    // thumbnail and preview are never name-only Auto's As Shot frame (#4669).
    let pairLanding = model.awaitsImportedAutoPair ? importedAuto.request : nil
    await pairLanding?.value
    guard !sidecarWritesDisabled else { return }
    let exitModel = model
    // Files bookmarks grant access on the resolved parent, not on child URLs.
    // Access extends the process sandbox, including the background writers.
    // This MainActor-isolated method acquires/releases on the main actor; keep
    // the balanced grant alive until the awaited XMP and cache writes finish.
    let scope = asset.scopeParentURL ?? asset.primaryURL?.deletingLastPathComponent()
    let accessing = scope?.startAccessingSecurityScopedResource() ?? false
    defer { if accessing { scope?.stopAccessingSecurityScopedResource() } }
    // Cache variants use the sidecar mtime: commit the final transaction
    // before capturing pixels and their cache revision.
    do {
      try await flushPendingSidecarWriteConfirmed()
      if let localStore = sidecarStore as? XMPSidecarStore {
        try await localStore.requireObservedRevisionCurrent()
      }
    } catch {
      // A changed external sidecar must not acquire a new preview/thumbnail
      // stamped as if the stale editor model had been saved (#5348).
      recordSidecarError(error)
      if let conflict = error as? XMPStoreError, case .externalConflict = conflict {
        sidecarWritesDisabled = true
      }
      previewPersistence.discardPendingImage()
      await previewPersistence.cancelAndJoin()
      return
    }
    _ = await latestRenderSchedule?.value
    await renderActor.awaitCurrentRenderIfInFlight()
    guard !sidecarWritesDisabled, model == exitModel else { return }
    // Cancellation alone cannot stop an encode/write already in progress.
    // Drain it before the current GPU frame can become the final sink write.
    guard await cancelAndJoinDisplayPreviewPersist(expectedModel: exitModel) else { return }
    // CPU render publishes enqueue a thumbnail write. Await a final write here
    // as well, so the reload signal below always follows the final pixels.
    if workflow.selectedVariantId == WorkflowContract.primaryVariantID,
      !exitModel.awaitsImportedAutoPair,
      !gpuFramePresented, previewIsFullRender, !isFullQualityDecoding,
      let url = asset.primaryURL, let image = renderedPreview
    {
      await ThumbnailLoader.shared.updateThumbnailFromRender(image, for: url)
      // The pair landed during this exit, before any refine could persist it.
      if pairLanding != nil {
        scheduleDisplayPreviewPersist(image)
        persistCurrentPreviewToCache()
      }
    }
    guard !sidecarWritesDisabled else { return }
    await refreshThumbnailFromCurrentGpuFrame(expectedModel: exitModel)
    guard !sidecarWritesDisabled, model == exitModel else { return }
    guard workflow.selectedVariantId == WorkflowContract.primaryVariantID else { return }
    await flushDisplayPreviewPersist(expectedModel: exitModel)
    guard !sidecarWritesDisabled, model == exitModel else { return }
    guard let url = asset.primaryURL else {
      // No file to render a thumbnail beside: the app's sink took the
      // developed preview, so the source's thumbnail is the one to show.
      guard previewPersistence.takeDidWrite() else { return }
      await ThumbnailLoader.shared.replaceSourcelessThumbnail(of: asset)
      DevelopedImageRevision.shared.didReplaceThumbnail(of: asset)
      return
    }
    DevelopedImageRevision.shared.didPersist(for: url)
  }

}
