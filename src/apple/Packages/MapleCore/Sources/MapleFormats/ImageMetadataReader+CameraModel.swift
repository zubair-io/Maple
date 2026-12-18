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

  /// When the photo was taken (EXIF `DateTimeOriginal`, its wall-clock time
  /// read as UTC like every other capture date), for a folder whose index
  /// hasn't recorded it yet. Reads the header only.
  public static func readCaptureDate(from url: URL) -> Date? {
    let options = [kCGImageSourceShouldCache: false] as CFDictionary
    guard let source = CGImageSourceCreateWithURL(url as CFURL, options),
      let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, options)
        as? [CFString: Any],
      let exif = properties[kCGImagePropertyExifDictionary] as? [CFString: Any],
      let original = exif[kCGImagePropertyExifDateTimeOriginal] as? String,
      let iso = ExifCaptureDate.iso8601UTC(fromExifString: original)
    else { return nil }
    return ISO8601FlexibleDateDecoding.date(from: iso)
  }
}
