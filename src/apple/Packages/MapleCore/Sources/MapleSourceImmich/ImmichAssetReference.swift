import Foundation

/// What an Immich photo carries as its `AssetRef.hostReference`: the server it
/// lives on. The asset id is the asset's `stableID`.
public struct ImmichAssetReference: Hashable, Sendable {
  public let server: URL

  public init(server: URL) {
    self.server = server
  }

  public var provenance: AssetRef.ThumbnailProvenance {
    .remote(origin: server.absoluteString)
  }
}

extension AssetRef {
  /// The Immich server this asset was listed from, when it was.
  public var immichServer: URL? {
    (hostReference as? ImmichAssetReference)?.server
  }
}
