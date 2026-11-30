/// A store whose sidecar can carry only a rating mirrored from elsewhere
/// (#6259). Such a sidecar authors no develop settings, so the editor seeds
/// white balance from the camera as it does for a photo with no sidecar.
public protocol CullingOnlySidecarStoreProtocol: SidecarStoreProtocol {
  func holdsOnlyCulling() async -> Bool
}
