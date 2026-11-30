import Foundation

extension AssetRef {
  /// Preserve browse identity and source routing while sharing the editor's
  /// existing temporary RAW copy. Browse refs themselves remain lightweight.
  init(sharingBytesOf asset: AssetRef, through source: RawRenderSource) {
    self.init(
      asset,
      bytesProvider: asset.bytesProvider.map { _ in
        { try await source.bytes(for: asset) }
      })
  }
}
