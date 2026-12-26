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
    XCTAssertTrue(listing.report.details.hasPrefix("Reason: none"), listing.report.details)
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
      "Reason: lost\nStorage 1, page 2, photos read 41, videos 0, panoramas 0, records unread 0\nRecords: none\npackets 3"
    )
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

  func testTheRecordNamesWhatTheDroneSentAndToWhom() {
    var trace = DJITrace()
    let update = DJIFrame(sender: 1, receiver: 2, set: 0, command: 0x99, payload: [1, 2])
    trace.receive(frame: update)
    trace.receive(frame: update)
    XCTAssertTrue(trace.facts.contains("Kinds sent: 00/99>02=2"))
  }

  func testATraceTellsWhatCameWithoutTheTimeTaken() {
    var trace = DJITrace()
    trace.beginPage()
    let header: [UInt8] = [0x08, 0x80, 1, 0, 8, 0, 3, 0]
    trace.receive(packet: header)
    trace.receive(packet: [0x08, 0x80, 1, 0, 16, 0, 3, 0])
    trace.receive(packet: [0x08, 0x80, 1, 0, 32, 0, 3, 0])
    let name = Array("DCIM/DJI_001/DJI_20260309142233_0001_D".utf8)
    trace.receive(
      message: DJIFrame(set: 0, command: 0x27, payload: [0x4a, 1] + name))
    trace.note("Asked for a page of the list.")
    let facts = trace.facts.joined(separator: "\n")
    XCTAssertTrue(facts.contains("Packets: 03=3"), facts)
    XCTAssertTrue(facts.contains("Packet steps: 16=1 8=1"), facts)
    XCTAssertTrue(facts.contains("List messages: 27/40:01=1"), facts)
    XCTAssertTrue(facts.contains("Asked for a page"), facts)
    let time = Array("20260309142233".utf8).map { String(format: "%02x", $0) }.joined()
    XCTAssertFalse(facts.contains(time), facts)
  }

  func testALongTraceKeepsItsStartAndItsEnd() {
    var trace = DJITrace()
    for number in 1...500 { trace.note("line \(number).") }
    let facts = trace.facts.joined(separator: "\n")
    XCTAssertTrue(facts.contains("line 1."))
    XCTAssertTrue(facts.contains("line 500."))
    XCTAssertFalse(facts.contains("line 200."))
  }

  func testAPageCutShortTellsWhichPartsCame() throws {
    var manifest = DJIManifest(sequence: 7)
    XCTAssertEqual(manifest.summary, "no part of it came")
    let size: UInt16 = 12
    try manifest.accept(
      [0x4a, 1] + .le16(size | 0x1000) + .le16(7) + .le32(3) + [1, 2])
    XCTAssertEqual(
      manifest.summary,
      "1 of at least 4 parts came, the first not among them, the last among them")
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
