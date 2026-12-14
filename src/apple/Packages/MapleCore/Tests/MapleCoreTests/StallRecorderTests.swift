// Release-build stall records (#6467).

import XCTest

@testable import MapleCore
@testable import MapleFormats

final class StallRecorderTests: XCTestCase {
  func test_ignoresPingsUnderTheThreshold() {
    var recorder = StallRecorder()
    XCTAssertFalse(recorder.record(milliseconds: 499, activity: "browse", at: Date()))
    XCTAssertTrue(recorder.records.isEmpty)
  }

  func test_foldsOneActivitysStallsWithinFiveSeconds() {
    var recorder = StallRecorder()
    let start = Date()
    XCTAssertTrue(recorder.record(milliseconds: 600, activity: "browse", at: start))
    XCTAssertFalse(
      recorder.record(milliseconds: 900, activity: "browse", at: start.addingTimeInterval(2)))
    XCTAssertTrue(
      recorder.record(milliseconds: 700, activity: "editing", at: start.addingTimeInterval(3)))
    XCTAssertTrue(
      recorder.record(milliseconds: 550, activity: "editing", at: start.addingTimeInterval(9)))
    XCTAssertEqual(recorder.records.map(\.activity), ["browse", "editing", "editing"])
    XCTAssertEqual(recorder.records[0].worstMilliseconds, 900)
    XCTAssertEqual(recorder.records[0].count, 2)
  }

  func test_keepsTheNewestTwoHundred() {
    var recorder = StallRecorder()
    let start = Date()
    for index in 0..<250 {
      recorder.record(
        milliseconds: 500 + index, activity: "browse", at: start.addingTimeInterval(Double(index) * 10))
    }
    XCTAssertEqual(recorder.records.count, 200)
    XCTAssertEqual(recorder.records.first?.worstMilliseconds, 550)
  }
}
