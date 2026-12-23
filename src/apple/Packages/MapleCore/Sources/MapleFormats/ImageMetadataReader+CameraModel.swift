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

  /// What the Browse grid needs from a photo's own header, in one read: when
  /// it was taken (EXIF `DateTimeOriginal`, its wall-clock time read as UTC
  /// like every other capture date) and its displayed width over its height.
  public static func readGridHeader(from url: URL) -> (captured: Date?, aspect: CGFloat?) {
    let options = [kCGImageSourceShouldCache: false] as CFDictionary
    guard let source = CGImageSourceCreateWithURL(url as CFURL, options),
      let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, options)
        as? [CFString: Any]
    else { return (nil, readPixelSize(from: url).flatMap(aspect(of:))) }
    let exif = properties[kCGImagePropertyExifDictionary] as? [CFString: Any]
    let captured = (exif?[kCGImagePropertyExifDateTimeOriginal] as? String)
      .flatMap(ExifCaptureDate.iso8601UTC(fromExifString:))
      .flatMap(ISO8601FlexibleDateDecoding.date(from:))
    let stored = number(properties[kCGImagePropertyPixelWidth]).flatMap { width in
      number(properties[kCGImagePropertyPixelHeight]).map { height in
        orientedPixelSize(
          width: width, height: height,
          orientationValue: number(properties[kCGImagePropertyOrientation]).map { Int($0) })
      }
    }
    return (captured, (stored ?? readPixelSize(from: url)).flatMap(aspect(of:)))
  }

  private static func aspect(of size: PixelSize) -> CGFloat? {
    size.width > 0 && size.height > 0 ? size.width / size.height : nil
  }
}
