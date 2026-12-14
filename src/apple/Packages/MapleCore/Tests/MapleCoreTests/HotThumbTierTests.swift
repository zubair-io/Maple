// The per-device packed JPEG tier in front of `.maple/thumbs/` (#6463, #6464).

import CoreImage
import ImageIO
import XCTest

@testable import MapleCore
@testable import MapleFormats

final class HotThumbTierTests: XCTestCase {
  private var tmp: URL!

  override func setUp() async throws {
    tmp = URL(fileURLWithPath: NSTemporaryDirectory())
      .appendingPathComponent("maple-hot-thumbs-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
  }

  override func tearDown() async throws {
    try? FileManager.default.removeItem(at: tmp)
  }

  private func avif(color: CIColor) throws -> Data {
    let swatch = CIImage(color: color).cropped(to: CGRect(x: 0, y: 0, width: 384, height: 256))
    return try XCTUnwrap(ThumbnailEncoder.encode(swatch, ctx: CIContext()))
  }

  private static func isJPEG(_ data: Data) -> Bool {
    data.prefix(2) == Data([0xFF, 0xD8])
  }

  func test_storesAndReadsBackPayloadsLargerThanTheFirstBuffer() throws {
    let tier = try XCTUnwrap(HotThumbTier(directory: tmp.appendingPathComponent("pack")))
    let small = Data(repeating: 7, count: 100)
    let large = Data((0..<200_000).map { UInt8($0 % 251) })
    tier.store(small, forKey: "small")
    tier.store(large, forKey: "large")
    XCTAssertEqual(tier.jpeg(forKey: "small"), small)
    XCTAssertEqual(tier.jpeg(forKey: "large"), large)
    XCTAssertNil(tier.jpeg(forKey: "absent"))
  }

  func test_entriesSurviveReopening() throws {
    let dir = tmp.appendingPathComponent("pack")
    let payload = Data(repeating: 3, count: 5_000)
    do {
      let tier = try XCTUnwrap(HotThumbTier(directory: dir))
      tier.store(payload, forKey: "k")
      tier.saveIndex()
    }
    let reopened = try XCTUnwrap(HotThumbTier(directory: dir))
    XCTAssertEqual(reopened.jpeg(forKey: "k"), payload)
  }

  func test_jpegCopyDecodesAndSkipsTransparentImages() throws {
    let source = try avif(color: CIColor(red: 0.2, green: 0.5, blue: 0.8))
    let copy = try XCTUnwrap(HotThumbTier.jpegCopy(of: source))
    XCTAssertTrue(Self.isJPEG(copy))
    XCTAssertNotNil(Self.decode(copy))

    let clear = CIImage(color: CIColor(red: 1, green: 0, blue: 0, alpha: 0.5))
      .cropped(to: CGRect(x: 0, y: 0, width: 64, height: 64))
    let context = CIContext()
    let png = try XCTUnwrap(
      context.pngRepresentation(
        of: clear, format: .RGBA8, colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!))
    XCTAssertNil(HotThumbTier.jpegCopy(of: png))
  }

  func test_diskCacheReadsTheCopyOnTheNextOpenAndMissesAfterAnEdit() async throws {
    let folder = tmp.appendingPathComponent("photos")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let original = folder.appendingPathComponent("IMG_0001.jpg")
    try Data("original".utf8).write(to: original)
    let thumb = try avif(color: CIColor(red: 0.9, green: 0.4, blue: 0.1))
    await ThumbnailDiskCache().storeThumbnailData(thumb, for: original)
    let tier = try XCTUnwrap(HotThumbTier(directory: tmp.appendingPathComponent("pack")))

    let firstOpen = await ThumbnailDiskCache(hotTier: tier).cachedThumbnail(for: original)
    XCTAssertEqual(firstOpen?.data, thumb)
    tier.waitForCopies()

    let nextRead = await ThumbnailDiskCache(hotTier: tier).cachedThumbnail(for: original)
    let nextOpen = try XCTUnwrap(nextRead)
    XCTAssertTrue(Self.isJPEG(nextOpen.data))
    XCTAssertTrue(nextOpen.isKnownDecodable)

    try Data("<x:xmpmeta/>".utf8).write(to: SidecarPath.sidecarURL(for: original))
    let afterEdit = await ThumbnailDiskCache(hotTier: tier).cachedThumbnail(for: original)
    XCTAssertNil(afterEdit, "an edit makes the AVIF stale and must not bring the copy back")
  }

  private static func decode(_ data: Data) -> CGImage? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
    return CGImageSourceCreateImageAtIndex(source, 0, nil)
  }
}
