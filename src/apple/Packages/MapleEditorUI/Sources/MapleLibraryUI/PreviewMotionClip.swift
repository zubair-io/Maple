import Foundation
import MapleLibrary

/// Full image's lookup for the partner clip of an Apple Live Photo pair
/// (#5448, #5544). The still names its partner in the folder listing, so the
/// clip is resolved straight from that link.
enum PreviewMotionClip {
  static let playLabel = "Play Live Photo"

  static func hasClip(for asset: AssetRef) -> Bool {
    asset.livePhoto?.role == .still
  }

  static func clipURL(for asset: AssetRef, source: (any ImageSource)?) async -> URL? {
    guard hasClip(for: asset) else { return nil }
    return await LivePhotoClip.playbackURL(for: asset, source: source)
  }
}
