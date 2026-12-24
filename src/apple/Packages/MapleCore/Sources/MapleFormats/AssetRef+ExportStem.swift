import Foundation

extension AssetRef {
  /// The base name an exported copy takes. Bytes-backed sources name a photo
  /// with its extension, so only a known media one is dropped: "IMG_1.v2" is
  /// a whole name.
  public var exportStem: String {
    let name = displayName as NSString
    let ext = name.pathExtension.lowercased()
    let isMedia =
      RAWExtensions.all.contains(ext) || NonRawImageExtensions.all.contains(ext)
      || VideoExtensions.all.contains(ext)
    return isMedia ? name.deletingPathExtension : displayName
  }
}
