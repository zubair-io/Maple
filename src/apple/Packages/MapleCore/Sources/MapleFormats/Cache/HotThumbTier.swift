// HotThumbTier.swift — per-device packed JPEG copies of `.maple/thumbs` AVIFs
// (#6463, #6464).
//
// A grid that opens a folder reads one AVIF per tile from `.maple/thumbs/` and
// decodes it in software. This tier keeps a JPEG copy of each thumbnail the
// grid has read, in a few large segment files under the app's Caches folder
// (`maple_thumb_pack_*`, the shared Rust `maple-browse` pack), so the next
// open reads from one open file and decodes JPEG, which ImageIO does in
// hardware. The `.maple/` AVIF stays the shared, travelling copy; this tier is
// disposable and never leaves the device.
//
// A copy is keyed on the original's and the XMP's source signature plus the
// AVIF's own file stamp, so a re-rendered thumbnail or an edited photo never
// gets an old copy back. Copies are made on a background queue after an AVIF
// read, never on the path that shows the tile.

import CoreGraphics
import Foundation
import ImageIO
import RawPipeline
import UniformTypeIdentifiers
import os

package final class HotThumbTier: Sendable {
  /// The pack under `Caches/app.justmaple.aperture/thumb-pack/`, or nil when it
  /// cannot be opened (the grid then reads `.maple/thumbs/` as before).
  package static let shared: HotThumbTier? = {
    guard let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
    else { return nil }
    let dir =
      caches
      .appendingPathComponent("app.justmaple.aperture", isDirectory: true)
      .appendingPathComponent("thumb-pack", isDirectory: true)
    return HotThumbTier(directory: dir)
  }()

  /// Stored grid thumbnails are 512 px on the long edge.
  static let storedLongEdge = 512
  static let jpegQuality = 0.85
  /// Copies waiting for the background queue; more are skipped, not queued,
  /// and are made the next time the AVIF is read.
  static let maxPendingCopies = 256

  // The Rust handle locks its own mutex around every call.
  nonisolated(unsafe) private let pack: OpaquePointer
  private let copies = DispatchQueue(label: "app.justmaple.aperture.hot-thumbs", qos: .background)
  private let pendingKeys = OSAllocatedUnfairLock(initialState: Set<String>())

  package init?(directory: URL) {
    try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    let opened: OpaquePointer? = directory.path.withCString { maple_thumb_pack_open($0) }
    guard let opened else { return nil }
    self.pack = opened
  }

  deinit {
    maple_thumb_pack_free(pack)
  }

  /// The key for `assetURL`'s thumbnail AVIF at `thumbURL`, or nil when the
  /// AVIF is absent (nothing to copy from, nothing to trust).
  package static func key(sourceSignature: String, thumbURL: URL, assetURL: URL) -> String? {
    guard let stat = PlainFileStat.read(atPath: thumbURL.path) else { return nil }
    let thumbStamp =
      "\(stat.fileNumber):\(stat.size):\(stat.modified.timeIntervalSinceReferenceDate.bitPattern)"
    return "thumb\(storedLongEdge)|\(sourceSignature)|\(thumbStamp)|\(assetURL.path)"
  }

  package func jpeg(forKey key: String) -> Data? {
    var needed: UInt = 0
    let first = read(key, capacity: 64 * 1024, needed: &needed)
    switch first {
    case .hit(let data): return data
    case .miss: return nil
    case .needsCapacity:
      guard case .hit(let data) = read(key, capacity: Int(needed), needed: &needed) else {
        return nil
      }
      return data
    }
  }

  private enum Read {
    case hit(Data)
    case miss
    case needsCapacity
  }

  private func read(_ key: String, capacity: Int, needed: inout UInt) -> Read {
    var buffer = Data(count: capacity)
    let rc = buffer.withUnsafeMutableBytes { bytes in
      key.withCString { cKey in
        maple_thumb_pack_get(
          pack, cKey, bytes.baseAddress?.assumingMemoryBound(to: UInt8.self), UInt(capacity),
          &needed)
      }
    }
    switch rc {
    case 0: return .hit(buffer.prefix(Int(needed)))
    case 100: return .needsCapacity
    default: return .miss
    }
  }

  package func store(_ jpeg: Data, forKey key: String) {
    _ = jpeg.withUnsafeBytes { bytes in
      key.withCString { cKey in
        maple_thumb_pack_put(
          pack, cKey, bytes.baseAddress?.assumingMemoryBound(to: UInt8.self), UInt(bytes.count))
      }
    }
  }

  package func saveIndex() {
    _ = maple_thumb_pack_save_index(pack)
  }

  /// Make a JPEG copy of `thumbnail` (the AVIF bytes just read) on the
  /// background queue. A key already waiting is not queued twice.
  package func copyLater(_ thumbnail: Data, forKey key: String) {
    let admitted = pendingKeys.withLock { keys -> Bool in
      guard keys.count < Self.maxPendingCopies, !keys.contains(key) else { return false }
      keys.insert(key)
      return true
    }
    guard admitted else { return }
    copies.async { [self] in
      defer { pendingKeys.withLock { _ = $0.remove(key) } }
      autoreleasepool {
        guard let jpeg = Self.jpegCopy(of: thumbnail) else { return }
        store(jpeg, forKey: key)
      }
    }
  }

  /// Waits for the copies queued so far. For tests.
  package func waitForCopies() {
    copies.sync {}
  }

  /// A JPEG of `thumbnail` with its orientation applied, or nil for bytes that
  /// do not decode and for images with see-through pixels, which JPEG would lose.
  package static func jpegCopy(of thumbnail: Data) -> Data? {
    guard let source = CGImageSourceCreateWithData(thumbnail as CFData, nil) else { return nil }
    let options: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceThumbnailMaxPixelSize: storedLongEdge,
      kCGImageSourceCreateThumbnailWithTransform: true,
      kCGImageSourceShouldCacheImmediately: true,
    ]
    guard let decoded = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary),
      let image = opaque(decoded)
    else { return nil }
    let output = NSMutableData()
    guard
      let destination = CGImageDestinationCreateWithData(
        output as CFMutableData, UTType.jpeg.identifier as CFString, 1, nil)
    else { return nil }
    CGImageDestinationAddImage(
      destination, image,
      [kCGImageDestinationLossyCompressionQuality: jpegQuality] as CFDictionary)
    guard CGImageDestinationFinalize(destination) else { return nil }
    return output as Data
  }

  /// `image` without its alpha channel, or nil when a pixel is see-through.
  /// Stored thumbnails are encoded from RGBA bitmaps, so an opaque photo still
  /// decodes with an alpha channel that has to be checked, not trusted.
  static func opaque(_ image: CGImage) -> CGImage? {
    guard image.alphaInfo != .alphaOnly else { return nil }
    if [.none, .noneSkipFirst, .noneSkipLast].contains(image.alphaInfo) { return image }
    let space = image.colorSpace ?? CGColorSpace(name: CGColorSpace.sRGB)!
    guard space.model == .rgb,
      let context = CGContext(
        data: nil, width: image.width, height: image.height, bitsPerComponent: 8,
        bytesPerRow: image.width * 4, space: space,
        bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue
          | CGBitmapInfo.byteOrder32Little.rawValue)
    else { return nil }
    context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    guard let pixels = context.data else { return nil }
    let bytes = UnsafeRawBufferPointer(start: pixels, count: image.width * image.height * 4)
    let alphaBytes = stride(from: 3, to: bytes.count, by: 4)
    guard alphaBytes.allSatisfy({ bytes[$0] == 255 }) else { return nil }
    guard
      let opaqueContext = CGContext(
        data: pixels, width: image.width, height: image.height, bitsPerComponent: 8,
        bytesPerRow: image.width * 4, space: space,
        bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue
          | CGBitmapInfo.byteOrder32Little.rawValue)
    else { return nil }
    return withExtendedLifetime(context) { opaqueContext.makeImage() }
  }
}
