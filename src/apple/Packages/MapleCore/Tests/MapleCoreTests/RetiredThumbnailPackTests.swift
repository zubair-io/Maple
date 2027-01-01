import XCTest

@testable import MapleFormats

final class RetiredThumbnailPackTests: XCTestCase {
  func test_removesThePackAndLeavesTheOtherCaches() throws {
    let caches = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-retired-pack-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: caches) }
    let app = caches.appendingPathComponent("app.justmaple.aperture")
    for name in ["thumb-pack", "sourceless-thumbs"] {
      let folder = app.appendingPathComponent(name)
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      try Data([1]).write(to: folder.appendingPathComponent("entry"))
    }

    RetiredThumbnailPack.remove(fromCaches: caches)
    RetiredThumbnailPack.remove(fromCaches: caches)

    XCTAssertEqual(
      try FileManager.default.contentsOfDirectory(atPath: app.path), ["sourceless-thumbs"])
  }
}
