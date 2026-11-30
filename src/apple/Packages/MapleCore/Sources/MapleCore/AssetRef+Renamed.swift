import Foundation

extension AssetRef {
  /// The reference SMB mutations (trash, move, rename, sidecar writes) hand
  /// to `SMBSource`, carrying the listed location so a byte-identical copy
  /// elsewhere on the share is never the one touched (#4705).
  public var smbMutationRef: ImageRef? {
    stableID.map {
      ImageRef(id: $0, displayName: displayName, smbPath: smbPath, smbSourceID: smbSourceID)
    }
  }

  /// Bind original delivery to the rename engine's confirmed share-relative
  /// path, including when its caller supplied a legacy ID-only reference.
  public func renamedSMB(
    to filename: String, at path: String, source: SMBSource, stack: RawJpegStack? = nil
  ) throws -> AssetRef {
    guard let stableID, let bytesProvider else { throw ImageSourceError.notFound(displayName) }
    let ext = (filename as NSString).pathExtension.lowercased()
    let ref = ImageRef(id: stableID, displayName: filename, smbPath: path, smbSourceID: smbSourceID)
    return AssetRef(
      displayName: filename, hintExtension: ext.isEmpty ? nil : ext,
      stableID: stableID, captureDate: captureDate, explicitIsRaw: explicitIsRaw,
      thumbnailProvenance: thumbnailProvenance, displayPreviewProvider: displayPreviewProvider,
      stack: stack,
      smbPath: path,
      smbSourceID: smbSourceID,
      originalFileWriter: { try await source.writeOriginal(for: ref, to: $0, onProgress: $1) },
      bytesProvider: bytesProvider)
  }

  /// Cloud original delivery is addressed by path. Rebind it to the
  /// rename response's new path instead of retaining the old closure.
  public func renamedCloud(
    to filename: String, at path: String, source: CloudSource, stack: RawJpegStack? = nil
  ) throws -> AssetRef {
    guard let catalog, let bytesProvider else { throw ImageSourceError.notFound(displayName) }
    let ext = (filename as NSString).pathExtension.lowercased()
    let ref = ImageRef(id: "fs:\(path)", displayName: filename)
    return AssetRef(
      displayName: filename, hintExtension: ext.isEmpty ? nil : ext,
      stableID: stableID, captureDate: captureDate, explicitIsRaw: explicitIsRaw,
      thumbnailProvenance: thumbnailProvenance, displayPreviewProvider: displayPreviewProvider,
      // Enrichment resolves a fresh address through its existing by-fspath fallback.
      catalog: CatalogRef(
        serverID: catalog.serverID, folderID: catalog.folderID, absPath: path, address: nil,
        originalStamp: catalog.originalStamp),
      stack: stack,
      originalFileWriter: { try await source.writeOriginal(for: ref, to: $0, onProgress: $1) },
      bytesProvider: bytesProvider)
  }
}
