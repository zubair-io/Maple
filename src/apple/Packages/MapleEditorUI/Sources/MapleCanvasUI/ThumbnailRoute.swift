import MapleRender
import MapleSourcePhotos

extension ThumbnailSource {
  /// The thumbnail route for `asset`: PhotoKit for a Photos-backed asset,
  /// otherwise the shared local loader.
  ///
  /// Routing is intrinsic to the asset first (#2299): a provenance tag, when
  /// present, is authoritative in both directions. The `source` check is a
  /// fallback for refs that carry no tag.
  public static func route(for asset: AssetRef, source: (any ImageSource)?) -> ThumbnailSource {
    let isPhotoKitBacked: Bool = {
      if let provenance = asset.thumbnailProvenance {
        return provenance == .photoKit
      }
      return asset.primaryURL == nil && source is PhotoKitSource
    }()
    if isPhotoKitBacked, let localID = asset.stableID {
      return .photoKit(localID: localID)
    }
    return .local(asset, source: source.map(ImageSourceBox.init))
  }
}
