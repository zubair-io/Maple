import Foundation

/// Puts an exported JPEG back into Immich next to its original (#6259): the
/// JPEG becomes the cover of a stack holding the original, and joins every
/// album the original is in. Nothing in Immich is replaced or deleted; sending
/// again adds a newer cover and keeps the earlier one in the stack.
public enum ImmichSendBack {
  public static func send(
    jpeg: URL, fileName: String, originalAssetID: String, culling: CullingState,
    client: ImmichClient
  ) async throws -> ImmichUploadResult {
    let missing = try await client.currentKey().missing(ImmichClient.sendBackPermissions)
    guard missing.isEmpty else { throw ImmichError.missingPermissions(missing) }
    let original = try await client.asset(id: originalAssetID)
    // The JPEG has the look baked in; its sidecar carries only the exported version's rating.
    let ratingSidecar = ImmichRating.immich(from: culling).map { ImmichRating.seedSidecar(rating: $0) }
    let uploaded = try await client.uploadJPEG(
      fileURL: jpeg, fileName: fileName, createdAt: original.captureDate ?? Date(),
      sidecar: ratingSidecar.map { Data($0.utf8) })
    // Immich merges an existing stack only when its primary is listed, so an earlier export stays.
    let earlierCovers = [original.stack?.primaryAssetId].compactMap { $0 }
      .filter { $0 != originalAssetID }
    _ = try await client.stack(assetIDs: [uploaded.id] + earlierCovers + [originalAssetID])
    for album in try await client.albums(containing: originalAssetID) {
      try await client.add(assetIDs: [uploaded.id], toAlbum: album.id)
    }
    return uploaded
  }
}
