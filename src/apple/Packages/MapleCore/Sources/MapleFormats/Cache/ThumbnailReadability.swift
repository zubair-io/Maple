import Foundation
import ImageIO
import os

package enum ThumbnailReadability {
  package static let checks = OSAllocatedUnfairLock(initialState: 0)

  /// Check that ImageIO can decode the cached image, not just read its header.
  /// Truncated AVIFs can expose valid dimensions while failing at pixel decode;
  /// accepting those bytes strands the grid and preview on placeholders. Decode
  /// only a tiny eager thumbnail here so the cache check stays inexpensive.
  package static func isUsable(_ data: Data) -> Bool {
    checks.withLock { $0 += 1 }
    guard
      let source = CGImageSourceCreateWithData(data as CFData, nil),
      CGImageSourceGetCount(source) > 0,
      CGImageSourceGetStatusAtIndex(source, 0) == .statusComplete,
      let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil)
        as? [CFString: Any],
      let width = properties[kCGImagePropertyPixelWidth] as? Int,
      let height = properties[kCGImagePropertyPixelHeight] as? Int
    else { return false }
    guard width > 0 && height > 0 else { return false }
    let decodeOptions: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceThumbnailMaxPixelSize: 32,
      kCGImageSourceShouldCacheImmediately: true,
    ]
    return CGImageSourceCreateThumbnailAtIndex(source, 0, decodeOptions as CFDictionary) != nil
  }
}
