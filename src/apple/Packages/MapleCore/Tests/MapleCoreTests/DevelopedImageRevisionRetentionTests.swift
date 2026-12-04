import Observation
import XCTest

@testable import MapleFormats
@testable import MapleRender

@MainActor
final class DevelopedImageRevisionRetentionTests: XCTestCase {
  func testLocalEditsEvictTheOldestRevisionWithoutReusingItsDecodeKey() {
    let revisions = DevelopedImageRevision()
    let first = URL(fileURLWithPath: "/photos/first.dng")
    let before = revisions.decodedKey(for: "first", url: first)
    revisions.didPersist(for: first)
    let afterEdit = revisions.decodedKey(for: "first", url: first)

    for index in 0..<1_024 {
      revisions.didPersist(for: URL(fileURLWithPath: "/photos/\(index).dng"))
    }

    XCTAssertEqual(revisions.revision(for: first), 0)
    XCTAssertNotEqual(revisions.decodedKey(for: "first", url: first), before)
    revisions.didPersist(for: first)
    XCTAssertNotEqual(revisions.decodedKey(for: "first", url: first), afterEdit)
  }

  func testRemoteEditStillReloadsAVisibleTileWhenHistoryIsFull() async {
    let revisions = DevelopedImageRevision()
    let first = asset("first")
    let firstTile = ThumbnailSource.local(first, source: nil)
    let firstDecodeKey = revisions.decodedKey(for: "first", source: firstTile)
    revisions.didReplaceThumbnail(of: first)
    for index in 0..<1_023 {
      revisions.didReplaceThumbnail(of: asset(String(index)))
    }

    let visible = asset("visible")
    let tile = ThumbnailSource.local(visible, source: nil)
    let before = revisions.reloadKey(for: "visible", source: tile)
    let changed = expectation(description: "The visible tile observes the edit")
    withObservationTracking {
      _ = revisions.reloadKey(for: "visible", source: tile)
    } onChange: {
      changed.fulfill()
    }
    revisions.didReplaceThumbnail(of: visible)
    await fulfillment(of: [changed], timeout: 1)

    XCTAssertNotEqual(revisions.reloadKey(for: "visible", source: tile), before)
    XCTAssertEqual(revisions.revision(for: firstTile), 0)
    let currentDecodeKey = revisions.decodedKey(for: "first", source: firstTile)
    XCTAssertNotEqual(currentDecodeKey, firstDecodeKey)
    let asyncDecodeKey = await revisions.decodedKeyAsync(for: "first", source: firstTile)
    XCTAssertEqual(asyncDecodeKey, currentDecodeKey)
    let untouched = ThumbnailSource.local(asset("untouched"), source: nil)
    XCTAssertEqual(revisions.reloadKey(for: "untouched", source: untouched), "untouched")
  }

  func testReeditingAPhotoKeepsItsRevisionWhileAnOlderEditIsEvicted() {
    let revisions = DevelopedImageRevision()
    let reedited = asset("reedited")
    let reeditedTile = ThumbnailSource.local(reedited, source: nil)
    let oldest = ThumbnailSource.local(asset("0"), source: nil)
    revisions.didReplaceThumbnail(of: reedited)
    for index in 0..<1_023 {
      revisions.didReplaceThumbnail(of: asset(String(index)))
    }

    revisions.didReplaceThumbnail(of: reedited)
    let reeditedKey = revisions.reloadKey(for: "reedited", source: reeditedTile)
    revisions.didReplaceThumbnail(of: asset("new"))

    XCTAssertEqual(revisions.reloadKey(for: "reedited", source: reeditedTile), reeditedKey)
    XCTAssertEqual(revisions.revision(for: oldest), 0)
  }

  private func asset(_ id: String) -> AssetRef {
    AssetRef(
      displayName: "\(id).dng", hintExtension: "dng", stableID: id,
      thumbnailProvenance: .remote(origin: "https://example.test"),
      bytesProvider: { throw CancellationError() })
  }
}
