import Foundation

extension BatchMetadataViewModel {
  /// Applies the touched fields to the photos the host writes. The host merges
  /// them into each photo's sidecar as it is now, so a rating or keyword
  /// changed elsewhere stays. An open photo saves its unsaved edits first, and
  /// then shows the new values without another save.
  func applyThroughHost(_ photos: [AssetRef], host: BatchMetadataHost) async
    -> [AssetRef.ID: any Error]
  {
    var failures: [AssetRef.ID: any Error] = [:]
    for asset in photos {
      do {
        try await sessions[asset.id]?.flushPendingSidecarWriteConfirmed()
      } catch {
        failures[asset.id] = error
      }
    }
    let ready = photos.filter { failures[$0.id] == nil }
    guard !ready.isEmpty else { return failures }
    let touched = touchedMetadata
    let refused = await host.write(ready, touched)
    for asset in ready where refused[asset.id] == nil {
      // Another variant keeps its own rating; going back to Primary reads it again.
      guard let session = sessions[asset.id], Self.editsPrimary(session) else { continue }
      await session.adoptSavedCulling { Self.applyTouchedCulling(touched, to: &$0) }
    }
    return failures.merging(refused) { unsaved, _ in unsaved }
  }
}
