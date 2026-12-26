import CryptoKit
import Foundation
import ImageIO

struct DJIOriginalReceipt: Sendable {
  let url: URL
  let bytes: Int64
  let sha256: String
  /// Nil for a video.
  var width: Int?
  var height: Int?
  let format: DJIFileFormat
}

/// Downloads an original and proves it whole. Never re-encodes it.
actor DJIOriginalTransfer {
  private let http: any DJIHTTP

  init(http: any DJIHTTP = DJIDroneHTTP()) { self.http = http }

  /// The receipt names a temporary file, which the caller moves or removes.
  func fetch(
    path: String, storage: Int, format: DJIFileFormat, listedBytes: Int64,
    progress: @escaping @Sendable (Int64) -> Void
  ) async throws -> DJIOriginalReceipt {
    let url = try DJIMedia.originalURL(path: path, storage: storage, format: format)
    let (file, response) = try await http.download(url, part: nil, progress: progress)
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

  /// Fetches a file piece by piece onto what `partial` already holds, so a
  /// lost connection costs one piece. The receipt names `partial` itself.
  func fetchInPieces(
    _ source: DJISource, storage: Int, partial: URL, pieceBytes: Int64 = pieceBytes,
    progress: @escaping @Sendable (Int64) -> Void
  ) async throws -> DJIOriginalReceipt {
    let url = try DJIMedia.originalURL(
      path: source.path, storage: storage, format: source.format)
    let files = FileManager.default
    if !files.fileExists(atPath: partial.path) {
      try files.createDirectory(
        at: partial.deletingLastPathComponent(), withIntermediateDirectories: true)
      try Data().write(to: partial)
    }
    // The list's size can be wrong; the server's is always this file's.
    let answer = try await http.head(url)
    var total =
      answer.statusCode == 200 && answer.expectedContentLength > 0
      ? answer.expectedContentLength : source.bytes
    var held = try Self.size(of: partial)
    if held > total {
      try Data().write(to: partial)
      held = 0
    }
    while held < total {
      try Task.checkCancellation()
      total = try await fetch(
        held..<min(held + pieceBytes, total), at: url, onto: partial, progress: progress)
      held = try Self.size(of: partial)
      progress(held)
    }
    do { return try inspect(partial, format: source.format) } catch let failure as DJIFailure {
      try? files.removeItem(at: partial)
      throw failure
    }
  }

  static let pieceBytes: Int64 = 64 * 1024 * 1024

  /// Returns the size the server gives the whole file.
  private func fetch(
    _ part: Range<Int64>, at url: URL, onto partial: URL,
    progress: @escaping @Sendable (Int64) -> Void
  ) async throws -> Int64 {
    let (file, response) = try await http.download(url, part: part) {
      progress(part.lowerBound + $0)
    }
    defer { try? FileManager.default.removeItem(at: file) }
    try Task.checkCancellation()
    let received = try Self.size(of: file)
    switch response.statusCode {
    case 206:
      guard
        let range = response.value(forHTTPHeaderField: "Content-Range")?
          .wholeMatch(of: /bytes (\d+)-(\d+)\/(\d+)/),
        Int64(range.1) == part.lowerBound, let last = Int64(range.2), let total = Int64(range.3),
        last == min(part.upperBound, total) - 1, received == last + 1 - part.lowerBound
      else { throw DJIFailure.message("A part of a file arrived with the wrong size.") }
      try Self.append(file, to: partial)
      return total
    case 200:
      // A server that does not know parts sends the whole file.
      guard received > 0, response.expectedContentLength == received else {
        throw DJIFailure.message("A file arrived with the wrong size.")
      }
      _ = try FileManager.default.replaceItemAt(partial, withItemAt: file)
      return received
    default:
      throw DJIFailure.message(
        "The drone did not send a complete original (HTTP \(response.statusCode)).")
    }
  }

  private static func append(_ file: URL, to partial: URL) throws {
    let reading = try FileHandle(forReadingFrom: file)
    defer { try? reading.close() }
    let writing = try FileHandle(forWritingTo: partial)
    defer { try? writing.close() }
    try writing.seekToEnd()
    while try autoreleasepool(invoking: {
      guard let block = try reading.read(upToCount: 1024 * 1024), !block.isEmpty else {
        return false
      }
      try writing.write(contentsOf: block)
      return true
    }) {}
  }

  func inspect(_ url: URL, format: DJIFileFormat = .dng) throws -> DJIOriginalReceipt {
    let image: TIFFPayloadValidator.ImageInfo? =
      switch format {
      case .dng: try TIFFPayloadValidator.validate(url)
      case .jpeg: try jpegDimensions(url)
      case .mp4, .mov: nil
      }
    if format.isVideo { try DJIVideoFile.validate(url) }
    return DJIOriginalReceipt(
      url: url, bytes: try Self.size(of: url), sha256: try Self.sha256(of: url),
      width: image?.width, height: image?.height, format: format)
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
