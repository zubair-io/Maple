import MapleCore
import XCTest

@testable import MapleLibraryUI

/// A row of the sources tree, Maple's or an app's, answers whether it took a
/// drop; photos dragged from the grid win over the file URLs they also carry.
@MainActor
final class AssetOrFileDropAcceptTests: XCTestCase {
  private let ids = [UUID(), UUID()]
  private let url = URL(fileURLWithPath: "/tmp/dropped.dng")

  private var photos: AssetOrFileDrop { .selection(DraggedAssetPayload(ids: ids)) }

  func testPhotosTheRowTakesAreReportedAsTaken() {
    var received: Set<AssetRef.ID> = []
    let taken = AssetOrFileDrop.accept(
      [photos],
      assets: { ids in
        received = ids
        return true
      },
      files: { _ in
        XCTFail("photos are not offered as files")
        return true
      })
    XCTAssertTrue(taken)
    XCTAssertEqual(received, Set(ids))
  }

  func testPhotosTheRowDeclinesAreReportedAsNotTaken() {
    let taken = AssetOrFileDrop.accept([photos], assets: { _ in false }, files: { _ in true })
    XCTAssertFalse(taken, "a host folder that does nothing with the photos fails the drop")
  }

  /// Maple's grid drag carries each photo's file URL as well. The ids go to
  /// the row and the URLs are not offered too, even when the row declines.
  func testAGridDragAlsoCarryingFilesGoesToThePhotosHandlerOnly() {
    var filesOffered = false
    let files: ([URL]) -> Bool = { _ in
      filesOffered = true
      return true
    }
    let gridDrag: [AssetOrFileDrop] = [photos, .file(url)]
    let accepted = AssetOrFileDrop.accept(gridDrag, assets: { _ in true }, files: files)
    XCTAssertTrue(accepted)
    let declined = AssetOrFileDrop.accept(gridDrag, assets: { _ in false }, files: files)
    XCTAssertFalse(declined)
    XCTAssertFalse(filesOffered)
  }

  func testFilesFromOutsideGoToTheFilesHandler() {
    var received: [URL] = []
    let taken = AssetOrFileDrop.accept(
      [.file(url)],
      assets: { _ in
        XCTFail("no photos in the drag")
        return true
      },
      files: { urls in
        received = urls
        return false
      })
    XCTAssertFalse(taken)
    XCTAssertEqual(received, [url])
    XCTAssertFalse(AssetOrFileDrop.accept([], assets: { _ in true }, files: { _ in true }))
  }
}
