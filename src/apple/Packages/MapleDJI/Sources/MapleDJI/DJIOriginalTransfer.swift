import CryptoKit
import Foundation
import ImageIO

struct DJIOriginalReceipt: Sendable {
  let url: URL
  let bytes: Int64
  let sha256: String
  let width: Int
  let height: Int
  let format: DJIPhotoFormat
}

/// Downloads an original and proves it whole. Never re-encodes it.
actor DJIOriginalTransfer {
  private let http: any DJIHTTP

  init(http: any DJIHTTP = DJIDroneHTTP()) { self.http = http }

  /// The receipt names a temporary file, which the caller moves or removes.
  func fetch(
    path: String, storage: Int, format: DJIPhotoFormat, listedBytes: Int64,
    progress: @escaping @Sendable (Int64) -> Void
  ) async throws -> DJIOriginalReceipt {
    let url = try DJIMedia.originalURL(path: path, storage: storage, format: format)
    let (file, response) = try await http.download(url, progress: progress)
    do {
      try Task.checkCancellation()
      guard response.statusCode == 200 else {
        throw DJIFailure.message(
          "The drone did not send a complete original (HTTP \(response.statusCode)).")
      }
      let received = try Self.size(of: file)
      // The list's size can be another file's, such as of a JPEG kept beside
      // the DNG; the server's is always this one's.
      let expected =
        response.expectedContentLength < 0 ? listedBytes : response.expectedContentLength
      guard received == expected else {
        throw DJIFailure.message("An original arrived with the wrong size.")
      }
      return try inspect(file, format: format)
    } catch {
      try? FileManager.default.removeItem(at: file)
      throw error
    }
  }

  func inspect(_ url: URL, format: DJIPhotoFormat = .dng) throws -> DJIOriginalReceipt {
    let image: TIFFPayloadValidator.ImageInfo =
      try format == .dng ? TIFFPayloadValidator.validate(url) : jpegDimensions(url)
    return DJIOriginalReceipt(
      url: url, bytes: try Self.size(of: url), sha256: try Self.sha256(of: url),
      width: image.width, height: image.height, format: format)
  }

  /// Asked of the disk each time; a URL keeps the size it was first told.
  private static func size(of url: URL) throws -> Int64 {
    let size = try FileManager.default.attributesOfItem(atPath: url.path)[.size] as? NSNumber
    return size?.int64Value ?? 0
  }

  static func sha256(of url: URL) throws -> String {
    let handle = try FileHandle(forReadingFrom: url)
    defer { try? handle.close() }
    var hash = SHA256()
    while try autoreleasepool(invoking: {
      guard let block = try handle.read(upToCount: 1024 * 1024), !block.isEmpty else {
        return false
      }
      hash.update(data: block)
      return true
    }) { try Task.checkCancellation() }
    return hash.finalize().map { String(format: "%02x", $0) }.joined()
  }

  private func jpegDimensions(_ url: URL) throws -> TIFFPayloadValidator.ImageInfo {
    let handle = try FileHandle(forReadingFrom: url)
    defer { try? handle.close() }
    let size = try handle.seekToEnd()
    guard size >= 4 else { throw DJIFailure.message("The JPEG original is truncated.") }
    try handle.seek(toOffset: 0)
    let first = try handle.read(upToCount: 2)
    guard first == Data([0xff, 0xd8]), try hasCompleteJPEG(url),
      let source = CGImageSourceCreateWithURL(
        url as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary),
      CGImageSourceGetType(source) as String? == "public.jpeg",
      CGImageSourceGetStatus(source) == .statusComplete,
      CGImageSourceGetCount(source) > 0,
      CGImageSourceGetStatusAtIndex(source, 0) == .statusComplete,
      let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
      let width = properties[kCGImagePropertyPixelWidth] as? Int,
      let height = properties[kCGImagePropertyPixelHeight] as? Int,
      width > 0, height > 0
    else { throw DJIFailure.message("The response is not a complete JPEG original.") }
    return TIFFPayloadValidator.ImageInfo(width: width, height: height)
  }

  // DJI's stitched panoramas carry data after the end marker (#5877).
  private func hasCompleteJPEG(_ url: URL) throws -> Bool {
    try Data(contentsOf: url, options: .mappedIfSafe).withUnsafeBytes {
      JPEGWalk.image(in: $0, at: 0) != nil
    }
  }
}
