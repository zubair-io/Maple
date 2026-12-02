import Foundation

extension AssetRef {
  /// The same asset with its bytes fetched through `bytesProvider`. A struct's stored
  /// properties can only be set from its own module, so the field copy lives here.
  package init(_ asset: AssetRef, bytesProvider: BytesProvider?) {
    id = asset.id
    primaryURL = asset.primaryURL
    displayNameOverride = asset.displayNameOverride
    hintExtension = asset.hintExtension
    self.bytesProvider = bytesProvider
    originalFileWriter = asset.originalFileWriter
    stableID = asset.stableID
    captureDate = asset.captureDate
    scopeParentURL = asset.scopeParentURL
    explicitIsRaw = asset.explicitIsRaw
    thumbnailProvenance = asset.thumbnailProvenance
    hostReference = asset.hostReference
    livePhoto = asset.livePhoto
    stack = asset.stack
    smbPath = asset.smbPath
    smbSourceID = asset.smbSourceID
    selectedSidecarURL = asset.selectedSidecarURL
  }
}
