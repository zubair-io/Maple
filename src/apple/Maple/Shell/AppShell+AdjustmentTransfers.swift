import MapleCore
import MapleLibraryUI
import SwiftUI

extension AppShell {
  /// Freeze the connected source with the operation. A later navigation must
  /// never redirect a pending write to a different folder or share.
  var batchAdjustmentLibrary: BatchAdjustmentLibrary? {
    let selection = librarySelection
    let immich: ImmichSavedSelection? =
      if case .host(let row) = selection { row.base as? ImmichSavedSelection } else { nil }
    let source = browseVM.currentSource
    let root = browseVM.currentScopeRoot
    let assets = browseVM.assets
    let scopeID: String
    switch selection {
    case .folder:
      guard let root else { return nil }
      scopeID = "file:" + root.standardizedFileURL.absoluteString
    case .photosFilter: scopeID = "photos:system-library"
    case .smbShare(let share):
      scopeID = "smb:\(share.host)/\(share.share)/\(share.username)"
    case .host:
      guard let immich else { return nil }
      scopeID = "immich:\(immich.server.absoluteString)/\(immich.scope.albumID ?? "timeline")"
    case .none: return nil
    }
    let store: @MainActor @Sendable (AssetRef) throws -> any SidecarStoreProtocol = { asset in
      if let url = asset.primaryURL {
        guard case .folder = selection, let root,
          url.standardizedFileURL.path.hasPrefix(root.standardizedFileURL.path + "/")
        else { throw BatchAdjustmentError.wrongLibrary }
        return XMPSidecarStore(rawURL: url)
      }
      guard let id = asset.stableID else { throw BatchAdjustmentError.wrongLibrary }
      switch selection {
      case .photosFilter:
        guard asset.thumbnailProvenance == .photoKit else {
          throw BatchAdjustmentError.wrongLibrary
        }
        return try PhotoKitSidecarStore(phassetLocalId: id)
      case .smbShare:
        guard asset.thumbnailProvenance == .smb, let smb = source as? SMBSource,
          let ref = asset.smbMutationRef
        else { throw BatchAdjustmentError.wrongLibrary }
        return SMBSidecarStore(source: smb, ref: ref)
      case .host:
        guard let server = immich?.server, asset.immichServer == server,
          let client = ImmichServerStore.client(for: server)
        else { throw BatchAdjustmentError.wrongLibrary }
        return try ImmichSidecarStore(server: server, assetID: id, client: client)
      default: throw BatchAdjustmentError.wrongLibrary
      }
    }
    return BatchAdjustmentLibrary(
      id: scopeID,
      resolve: { target in
        if let asset = assets.first(where: { $0.adjustmentTransferID == target.id }) {
          _ = try store(asset)
          return asset
        }
        if let url = target.url {
          guard target.id == url.standardizedFileURL.absoluteString else {
            throw BatchAdjustmentError.invalidOperation
          }
          let asset = AssetRef(url: url, scopeParentURL: root)
          _ = try store(asset)
          return asset
        }
        // SMB IDs require the connected source's current path map. Never
        // reconstruct an unknown ID: its fallback path could create a sidecar
        // for a deleted photo. Reopen the containing folder before retrying.
        if case .smbShare = selection { throw CocoaError(.fileNoSuchFile) }
        guard let source else { throw BatchAdjustmentError.wrongLibrary }
        let provenance: AssetRef.ThumbnailProvenance
        let hostReference: (any Hashable & Sendable)?
        switch selection {
        case .photosFilter: (provenance, hostReference) = (.photoKit, nil)
        case .smbShare: (provenance, hostReference) = (.smb, nil)
        case .host:
          guard let immich else { throw BatchAdjustmentError.wrongLibrary }
          let reference = ImmichAssetReference(server: immich.server)
          (provenance, hostReference) = (reference.provenance, reference)
        default: throw BatchAdjustmentError.wrongLibrary
        }
        let ref = ImageRef(id: target.id, displayName: target.name)
        return AssetRef(
          displayName: target.name, hintExtension: target.hintExtension, stableID: target.id,
          explicitIsRaw: target.isRaw, thumbnailProvenance: provenance,
          hostReference: hostReference,
          bytesProvider: { try await source.rawBytes(for: ref) })
      },
      session: { asset in
        existingSession(for: asset.id)
      }, store: store)
  }
}
