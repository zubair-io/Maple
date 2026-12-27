// Every kind of RAW gets a thumbnail of its own picture (#6860), whatever
// preview its camera put inside: the whole folder at once from nothing, then
// again from what was stored. Apple's decoder is the independent reference.

import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers
import XCTest

@testable import MapleCore
@testable import MapleEditModel
@testable import MapleFormats
@testable import MapleRender

final class RawThumbnailPictureTests: XCTestCase {
  private static let samples = [
    "test_0006.DNG",  // small preview and a larger JPEG
    "test_0008.RAF",
    "test_0010.CR2",  // full-size JPEG
    "test_0011.ARW",
    "test_0013.DNG",
    "test_0014.NEF",
    "test_0015.dng",  // small preview only
    "test_0016.X3F",
    "test_0017.dng",
    "pano_00/0000.DNG",  // a drone's 100 MP DNG with a small preview
    "test_0018.dng",  // no preview at all, as the next three
    "test_0020.dng",
    "pano_02/frame_0000.dng",
    "pano_02/frame_0003.dng",
  ]
  private static let side = 24
  private var folder: URL!

  override func setUpWithError() throws {
    folder = FileManager.default.temporaryDirectory.appendingPathComponent("raw-\(UUID())")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  }

  override func tearDownWithError() throws { try FileManager.default.removeItem(at: folder) }

  private func copy(_ sample: String, as name: String? = nil) throws -> URL {
    guard let original = rawDerivativeFixture("test-fixtures/raws/\(sample)") else {
      throw XCTSkip("the sample \(sample) is not on this machine")
    }
    let copy = folder.appendingPathComponent(
      name ?? "\(UUID().uuidString)-\(original.lastPathComponent)")
    try FileManager.default.copyItem(at: original, to: copy)
    return copy
  }

  /// The picture's brightness on a small square, 0 to 1.
  private func brightness(_ image: CGImage) throws -> [Double] {
    let side = Self.side
    var pixels = [UInt8](repeating: 0, count: side * side)
    try pixels.withUnsafeMutableBytes { buffer in
      let context = try XCTUnwrap(
        CGContext(
          data: buffer.baseAddress, width: side, height: side, bitsPerComponent: 8,
          bytesPerRow: side, space: CGColorSpaceCreateDeviceGray(),
          bitmapInfo: CGImageAlphaInfo.none.rawValue))
      context.interpolationQuality = .high
      context.draw(image, in: CGRect(x: 0, y: 0, width: side, height: side))
    }
    return pixels.map { Double($0) / 255 }
  }

  private func image(from data: Data) throws -> CGImage {
    let source = try XCTUnwrap(CGImageSourceCreateWithData(data as CFData, nil))
    return try XCTUnwrap(CGImageSourceCreateImageAtIndex(source, 0, nil))
  }

  private func reference(_ url: URL) -> CGImage? {
    guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
    let options: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceCreateThumbnailWithTransform: true,
      kCGImageSourceThumbnailMaxPixelSize: 512,
    ]
    return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
  }

  /// 1 for the same picture at any exposure, about 0 for unrelated ones.
  private func likeness(_ a: [Double], _ b: [Double]) -> Double {
    func centred(_ values: [Double]) -> [Double] {
      let mean = values.reduce(0, +) / Double(values.count)
      return values.map { $0 - mean }
    }
    let (a, b) = (centred(a), centred(b))
    let size = (a.map { $0 * $0 }.reduce(0, +) * b.map { $0 * $0 }.reduce(0, +)).squareRoot()
    return size == 0 ? 0 : zip(a, b).map(*).reduce(0, +) / size
  }

  private func loadAll(_ urls: [URL]) async -> [URL: Data] {
    let loader = ThumbnailLoader()
    return await withTaskGroup(of: (URL, Data?).self) { group in
      for url in urls { group.addTask { (url, await loader.load(for: url)) } }
      var loaded: [URL: Data] = [:]
      for await (url, data) in group { loaded[url] = data }
      return loaded
    }
  }

  func testAFolderOfEveryKindOfRawShowsTheRightPictures() async throws {
    let urls = try Self.samples.map { try copy($0) }
    await ThumbnailDiskCache.shared.configure(folderURL: folder)
    let clock = ContinuousClock()
    var cold: [URL: Data] = [:]
    let coldTime = await clock.measure { cold = await loadAll(urls) }
    var warm: [URL: Data] = [:]
    let warmTime = await clock.measure { warm = await loadAll(urls) }
    print("RAW folder: \(coldTime) from nothing, \(warmTime) again")

    var shown: [[Double]] = []
    var expected: [[Double]?] = []
    for (sample, url) in zip(Self.samples, urls) {
      let first = try XCTUnwrap(cold[url], "\(sample): no thumbnail")
      XCTAssertEqual(warm[url], first, "\(sample): another picture the second time")
      let picture = try image(from: first)
      if let directory = ProcessInfo.processInfo.environment["MAPLE_RAW_PICTURES"] {
        try write(picture, to: directory, as: url)
        if let other = reference(url) { try write(other, to: directory, as: url, "reference") }
      }
      shown.append(try brightness(picture))
      expected.append(try reference(url).map { try brightness($0) })
    }
    for (index, sample) in Self.samples.enumerated() {
      guard let expected = expected[index] else {
        print("\(sample): Apple cannot decode it, not compared")
        continue
      }
      let scores = shown.map { likeness($0, expected) }
      print("\(sample): \(scores[index])")
      XCTAssertGreaterThan(scores[index], 0.85, sample)
    }
  }

  func testAnEditedRawShowsItsEdit() async throws {
    let plain = try copy("test_0010.CR2")
    let edited = try copy("test_0010.CR2")
    let xml = XMPSerializer.serialize(
      model: AdjustmentModel(exposure: -3), culling: CullingState())
    try Data(xml.utf8).write(to: SidecarPath.sidecarURL(for: edited))
    await ThumbnailDiskCache.shared.configure(folderURL: folder)
    let loaded = await loadAll([plain, edited])
    let before = try brightness(try image(from: try XCTUnwrap(loaded[plain])))
    let after = try brightness(try image(from: try XCTUnwrap(loaded[edited])))
    XCTAssertGreaterThan(likeness(before, after), 0.7, "still the same photo")
    XCTAssertLessThan(after.reduce(0, +), before.reduce(0, +) * 0.6, "three stops darker")
  }

  private func write(
    _ image: CGImage, to directory: String, as url: URL, _ suffix: String = "maple"
  ) throws {
    let name = "\(url.lastPathComponent.dropFirst(37))-\(suffix).png"
    let destination = try XCTUnwrap(
      CGImageDestinationCreateWithURL(
        URL(fileURLWithPath: directory).appendingPathComponent(name) as CFURL,
        UTType.png.identifier as CFString, 1, nil))
    CGImageDestinationAddImage(destination, image, nil)
    XCTAssertTrue(CGImageDestinationFinalize(destination))
  }
}
