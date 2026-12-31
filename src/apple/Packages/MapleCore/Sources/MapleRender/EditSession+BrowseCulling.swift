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

  /// Shows what another writer has already put in the sidecar. It is not an edit of this
  /// session, so nothing is saved or queued for it. An open session shows the sidecar as it
  /// is now. One that is not open yet shows `change`, and reads the sidecar again when it
  /// opens; a rating the user changed meanwhile stays on top and queued.
  package func adoptSavedCulling(_ change: (inout CullingState) -> Void) async {
    if !hasLoadedSidecar { await sidecarStore?.discardLoaded() }
    guard !hasLoadedSidecar else {
      await adoptReplacedSidecar()
      return
    }
    var saved = culling
    change(&saved)
    isHydratingInitialState = true
    culling = queuedCullingPatch?.applied(to: saved) ?? saved
    isHydratingInitialState = false
  }
}
