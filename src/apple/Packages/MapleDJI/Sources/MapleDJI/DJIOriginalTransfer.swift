import CryptoKit
import Foundation
import ImageIO

public struct DJIOriginalReceipt: Sendable {
  public let url: URL
  public let bytes: Int64
  public let sha256: String
  public let width: Int
  public let height: Int
  public let format: DJIPhotoFormat
}

/// Reads the downloaded file, never re-encodes it. Work stays off the UI actor.
actor DJIOriginalTransfer {
  func download(
    path: String, storage: Int, directory: URL, format: DJIPhotoFormat = .dng,
    listedBytes: UInt32? = nil,
    progress: @escaping @MainActor @Sendable (Int64, Int64) -> Void
  ) async throws -> DJIOriginalReceipt {
    let url = try DJIMedia.originalURL(path: path, storage: storage, format: format)
    let configuration = URLSessionConfiguration.ephemeral
    configuration.timeoutIntervalForRequest = 20
    configuration.timeoutIntervalForResource = 600
    configuration.urlCache = nil
    configuration.httpMaximumConnectionsPerHost = 1
    let session = URLSession(configuration: configuration)
    defer { session.invalidateAndCancel() }
    let delegate = DownloadObserver(progress: progress)
    let (temporary, response) = try await session.download(from: url, delegate: delegate)
    defer { try? FileManager.default.removeItem(at: temporary) }
    try Task.checkCancellation()
    guard let http = response as? HTTPURLResponse, http.statusCode == 200 else {
      throw ProbeFailure.message(
        "The drone did not return a complete original (HTTP \((response as? HTTPURLResponse)?.statusCode ?? 0))."
      )
    }
    let inspected: DJIOriginalReceipt
    do {
      inspected = try inspect(temporary, format: format)
    } catch {
      // #5877: retain one bounded rejected JPEG response for USB inspection during
      // hardware qualification. It is unverified, temporary, and never offered as an import.
      if format == .jpeg,
        let size = try? temporary.resourceValues(forKeys: [.fileSizeKey]).fileSize,
        size <= 512 * 1024 * 1024
      {
        let diagnostic = FileManager.default.temporaryDirectory.appendingPathComponent(
          "Maple-DJI-Rejected-JPEG.bin")
        try? FileManager.default.removeItem(at: diagnostic)
        try? FileManager.default.copyItem(at: temporary, to: diagnostic)
      }
      throw error
    }
    if response.expectedContentLength >= 0, response.expectedContentLength != inspected.bytes {
      throw ProbeFailure.message("The downloaded byte count does not match Content-Length.")
    }
    if let listedBytes, listedBytes > 0, inspected.bytes != Int64(listedBytes) {
      throw ProbeFailure.message(
        "The received file does not match the original's catalogue byte count.")
    }
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    let destination = directory.appendingPathComponent(
      "\(name)-\(UUID().uuidString).\(format.rawValue)")
    try Task.checkCancellation()
    try FileManager.default.moveItem(at: temporary, to: destination)
    return DJIOriginalReceipt(
      url: destination, bytes: inspected.bytes, sha256: inspected.sha256,
      width: inspected.width, height: inspected.height, format: format)
  }

  func inspect(_ url: URL, format: DJIPhotoFormat = .dng) throws -> DJIOriginalReceipt {
    let image: TIFFPayloadValidator.ImageInfo =
      try format == .dng ? TIFFPayloadValidator.validate(url) : jpegDimensions(url)
    let handle = try FileHandle(forReadingFrom: url)
    defer { try? handle.close() }
    let size = try handle.seekToEnd()
    try handle.seek(toOffset: 0)
    var hash = SHA256()
    while let block = try handle.read(upToCount: 1024 * 1024), !block.isEmpty {
      try Task.checkCancellation()
      hash.update(data: block)
    }
    return DJIOriginalReceipt(
      url: url, bytes: Int64(size),
      sha256: hash.finalize().map { String(format: "%02x", $0) }.joined(),
      width: image.width, height: image.height, format: format)
  }

  private func jpegDimensions(_ url: URL) throws -> TIFFPayloadValidator.ImageInfo {
    let handle = try FileHandle(forReadingFrom: url)
    defer { try? handle.close() }
    let size = try handle.seekToEnd()
    guard size >= 4 else { throw ProbeFailure.message("The JPEG original is truncated.") }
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
    else { throw ProbeFailure.message("The response is not a complete JPEG original.") }
    return TIFFPayloadValidator.ImageInfo(width: width, height: height)
  }

  private func hasCompleteJPEG(_ url: URL) throws -> Bool {
    // DJI's full panorama includes trailing data after EOI (#5877). Walk JPEG
    // markers so an EXIF thumbnail's EOI cannot validate a truncated main image.
    let data = try Data(contentsOf: url, options: .mappedIfSafe)
    var offset = 2
    var entropy = false
    var hasScan = false
    while offset < data.count {
      if data[offset] != 0xff {
        guard entropy else { return false }
        offset += 1
        continue
      }
      offset += 1
      while offset < data.count && data[offset] == 0xff { offset += 1 }
      guard offset < data.count else { return false }
      let marker = data[offset]
      offset += 1
      if marker == 0 {
        if entropy { continue }
        return false
      }
      if (0xd0...0xd7).contains(marker) {
        guard entropy else { return false }
        continue
      }
      if marker == 0xd9 { return hasScan }
      if marker == 0x01 { continue }
      guard marker != 0xd8, offset + 2 <= data.count else { return false }
      let length = Int(data[offset]) << 8 | Int(data[offset + 1])
      guard length >= 2, length <= data.count - offset else { return false }
      offset += length
      entropy = marker == 0xda
      hasScan = hasScan || entropy
    }
    return false
  }
}

private final class DownloadObserver: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
  let progress: @MainActor @Sendable (Int64, Int64) -> Void
  init(progress: @escaping @MainActor @Sendable (Int64, Int64) -> Void) {
    self.progress = progress
  }
  func urlSession(
    _ session: URLSession, downloadTask: URLSessionDownloadTask,
    didFinishDownloadingTo location: URL
  ) {
    // The async download API owns the temporary file; publish its final byte count here.
    let size = (try? location.resourceValues(forKeys: [.fileSizeKey]).fileSize).map(Int64.init) ?? 0
    Task { @MainActor in progress(size, size) }
  }
  func urlSession(
    _ session: URLSession, downloadTask: URLSessionDownloadTask,
    didWriteData bytesWritten: Int64, totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64
  ) {
    Task { @MainActor in progress(totalBytesWritten, totalBytesExpectedToWrite) }
  }
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse,
    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void
  ) {
    completionHandler(nil)
  }
}
