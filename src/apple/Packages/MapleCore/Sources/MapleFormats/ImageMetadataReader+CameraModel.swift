import Foundation
import ImageIO

extension ImageMetadataReader {
  /// The camera's model name (TIFF `Model`), for the Browse Camera filter
  /// (#6699). Nil when the file can't be opened or names no camera.
  public static func readCameraModel(from url: URL) -> String? {
    let options = [kCGImageSourceShouldCache: false] as CFDictionary
    guard let source = CGImageSourceCreateWithURL(url as CFURL, options),
      let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, options)
        as? [CFString: Any],
      let tiff = properties[kCGImagePropertyTIFFDictionary] as? [CFString: Any],
      let model = tiff[kCGImagePropertyTIFFModel] as? String
    else { return nil }
    let trimmed = model.trimmingCharacters(in: .whitespacesAndNewlines)
    return trimmed.isEmpty ? nil : trimmed
  }
}
