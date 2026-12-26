import XCTest

@testable import MapleDJI

@MainActor
final class DJIPhotoListingTests: XCTestCase {
  private func page(_ numbers: ClosedRange<UInt32>) -> DJICatalogue {
    let photos = numbers.map {
      DJIPhoto(id: 0x4000_0000 | $0, listedBytes: 100, originalPath: "DCIM/DJI_001/\($0).DNG")
    }
    return DJICatalogue(
      photos: photos, recordCount: photos.count, handles: Set(photos.map(\.handle)))
  }

  /// Newest first, then only the last photo again, as the drone ends a list.
  private func answer(_ cursor: UInt32) -> DJICatalogue {
    switch cursor & 0xffff {
    case 1: page(50...90)
    case 50: page(10...50)
    default: page(10...10)
    }
  }

  func testALostPageIsAskedForAgain() async throws {
    var asked: [UInt32] = []
    let listing = try await DJIPhotoListing.read(storage: 1) { cursor, attempt in
      asked.append(cursor & 0xffff)
      if cursor & 0xffff == 50, attempt < DJIPhotoListing.tries { throw DJIFailure.message("lost") }
      return self.answer(cursor)
    } facts: {
      []
    }
    XCTAssertEqual(asked, [1, 50, 50, 50, 10])
    XCTAssertEqual(listing.photos.count, 81)
    XCTAssertNil(listing.problem)
  }

  func testAPageThatNeverComesKeepsThePhotosBeforeIt() async throws {
    let listing = try await DJIPhotoListing.read(storage: 1) { cursor, _ in
      if cursor & 0xffff == 50 { throw DJIFailure.message("lost") }
      return self.answer(cursor)
    } facts: {
      ["packets 3"]
    }
    XCTAssertEqual(listing.photos.count, 41)
    XCTAssertEqual(
      listing.problem?.details,
      "Reason: lost\nStorage 1, page 2, photos read 41, records unread 0\npackets 3")
  }

  func testAnUnreadRecordIsToldWithTheWholeRest() async throws {
    let listing = try await DJIPhotoListing.read(storage: 1) { cursor, _ in
      var page = self.answer(cursor)
      if cursor & 0xffff == 50 {
        page.unreadCount = 1
        page.unreadSample = [1, 2, 3, 4, 0xab]
      }
      return page
    } facts: {
      []
    }
    XCTAssertEqual(listing.photos.count, 81)
    XCTAssertEqual(listing.problem?.details.hasSuffix("Unread record: 00000000ab"), true)
  }

  func testStoppingIsNotAProblem() async {
    do {
      _ = try await DJIPhotoListing.read(storage: 1) { _, _ in
        throw CancellationError()
      } facts: {
        []
      }
      XCTFail("stopped")
    } catch { XCTAssertTrue(error is CancellationError) }
  }
}
