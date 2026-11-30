// ThumbnailDiskCacheSourcelessFileTests — the grid scroll run counts cached
// Photos thumbnails with `hasSourcelessThumbnailFile`, which must see what
// `storeThumbnailData` wrote without loading it.

import XCTest

@testable import MapleCore
@testable import MapleFormats

final class ThumbnailDiskCacheSourcelessFileTests: XCTestCase {
  func testAStoredThumbnailIsFoundOnDiskByAFreshCache() async {
    let key = "scroll-run-\(UUID().uuidString)"
    await ThumbnailDiskCache().storeThumbnailData(Data("thumb".utf8), forKey: key)

    XCTAssertTrue(ThumbnailDiskCache().hasSourcelessThumbnailFile(forKey: key))
  }

  func testAKeyNeverStoredIsNotFound() {
    XCTAssertFalse(
      ThumbnailDiskCache().hasSourcelessThumbnailFile(forKey: "scroll-run-\(UUID().uuidString)"))
  }
}
