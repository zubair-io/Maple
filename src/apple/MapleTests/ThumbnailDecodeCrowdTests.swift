// ThumbnailDecodeCrowdTests.swift — opening a folder whose thumbnails are
// all in memory decodes many of them at once. ImageIO's AVIF decoder waits
// for helper threads of its own, so decodes that fill Swift's shared threads
// wait for each other and never finish (#6860).
//
// The check waits on an XCTest expectation, not `await`, so it still reports
// when every shared thread is held.

import CoreImage
import XCTest

@testable import MapleFormats
@testable import MapleRender

final class ThumbnailDecodeCrowdTests: XCTestCase {
  private var folder: URL!

  override func setUpWithError() throws {
    folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("crowd-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  }

  override func tearDown() {
    try? FileManager.default.removeItem(at: folder)
  }

  func testAFolderOfThumbnailsInMemoryOpens() throws {
    let thumbnail = try storedThumbnail()
    let count = 8 * ProcessInfo.processInfo.activeProcessorCount
    let urls = (0..<count).map { folder.appendingPathComponent("photo-\($0).jpg") }
    let stored = expectation(description: "every thumbnail is stored")
    Task {
      for url in urls {
        try? thumbnail.write(to: url)
        await ThumbnailDiskCache.shared.storeThumbnailData(thumbnail, for: url)
      }
      stored.fulfill()
    }
    wait(for: [stored], timeout: 60)

    let shown = expectation(description: "every thumbnail is shown")
    shown.expectedFulfillmentCount = count
    for url in urls {
      Task(priority: .userInitiated) {
        guard let data = await ThumbnailLoader.shared.load(for: url),
          await ThumbnailDecoder.image(for: data, key: url.path) != nil
        else { return }
        shown.fulfill()
      }
    }
    wait(for: [shown], timeout: 60)
  }

  /// Noise at the stored size, so that a decode takes as long as a photo's.
  private func storedThumbnail() throws -> Data {
    let noise = try XCTUnwrap(CIFilter(name: "CIRandomGenerator")?.outputImage)
      .cropped(to: CGRect(x: 0, y: 0, width: 512, height: 384))
    return try XCTUnwrap(ThumbnailEncoder.encode(noise, ctx: CIContext()))
  }
}
