import Foundation

extension AssetRef {
  /// The base name an exported copy takes. `displayName` already lacks the
  /// extension when it comes from a file URL. Bytes-backed sources name a photo
  /// with it, so only a known media one is dropped: "IMG_1.v2" is a whole name.
  public var exportStem: String {
    guard let given = displayNameOverride, !given.isEmpty else { return displayName }
    let name = given as NSString
    let ext = name.pathExtension.lowercased()
    let isMedia =
      RAWExtensions.all.contains(ext) || NonRawImageExtensions.all.contains(ext)
      || VideoExtensions.all.contains(ext)
    return isMedia ? name.deletingPathExtension : given
  }
}
