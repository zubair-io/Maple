import Foundation

extension EditSession {
  /// What a Browse tile shows (rating, flag, hidden) without the rest of
  /// `loadSidecar()`: its as-shot white balance read opens the original, and
  /// on a network share those opens for every tile scrolled into view made
  /// the next tiles' cached thumbnails wait (#6464). Edits still hydrate
  /// through `loadSidecar()`, which re-reads the sidecar and merges.
  public func loadCullingForBrowse() async {
    guard !hasLoadedSidecar, !hasBrowseCulling, let store = sidecarStore else { return }
    let saved: (AdjustmentModel, CullingState)?
    do {
      saved = try await store.loadIfPresent()
    } catch {
      // A failed read (an SMB drop) is not an absent sidecar: the next appearance retries.
      return
    }
    guard !Task.isCancelled, !hasLoadedSidecar else { return }
    hasBrowseCulling = true
    guard let (_, savedCulling) = saved else { return }
    isHydratingInitialState = true
    culling = queuedCullingPatch?.applied(to: savedCulling) ?? savedCulling
    isHydratingInitialState = false
  }

  /// Shows culling that is already in the sidecar. No save is scheduled.
  package func adoptSavedCulling(_ change: (inout CullingState) -> Void) {
    // The store may answer the coming `loadSidecar()` with what Browse read
    // before the change, so the change waits and is merged over that.
    isHydratingInitialState = hasLoadedSidecar || !hasBrowseCulling
    defer { isHydratingInitialState = false }
    change(&culling)
  }
}
