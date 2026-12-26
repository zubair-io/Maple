import XCTest

@testable import MapleDJI

final class DJIDayTests: XCTestCase {
  private let english = Locale(identifier: "en_GB")

  private func photo(_ digits: String) -> DJIImportItem {
    let photo = DJIPhoto(
      id: 0x4001_0001, listedBytes: 1, originalPath: "DCIM/DJI_001/DJI_\(digits)_0001_D.DNG")
    return DJIImportItem(kind: .photo(photo), captured: photo.named)
  }

  private func panorama(_ name: String, _ captured: Date?) -> DJIImportItem {
    DJIImportItem(
      kind: .panorama(
        DJIPanoramaFolder(
          storage: 1, path: "DCIM/PANORAMA/\(name)/", first: nil, fileDate: captured)),
      captured: captured)
  }

  func testPicturesAreGroupedByTheDronesOwnDay() throws {
    let late = photo("20260309235959")
    let early = photo("20260308000001")
    let days = DJIDay.days(of: [
      late, panorama("001_0437", late.captured), early, panorama("001_0001", nil),
    ])
    XCTAssertEqual(days.map(\.id), ["2026-03-09", "2026-03-08", ""])
    XCTAssertEqual(days.map { $0.name(locale: english) }, ["mon 9", "sun 8", "No date"])
    XCTAssertEqual(days.map(\.count.text), ["1 photo and 1 panorama", "1 photo", "1 panorama"])
    XCTAssertEqual(DJIDay.range(of: days, locale: english), "8 Mar – 9 Mar")
    XCTAssertEqual(DJIDay.range(of: Array(days.prefix(1)), locale: english), "9 Mar")
    let now = try XCTUnwrap(late.captured)
    XCTAssertEqual(days[0].month(now: now, locale: english), "March")
    XCTAssertEqual(
      days[0].month(now: now.addingTimeInterval(400 * 86_400), locale: english), "March 2026")
    XCTAssertNil(days[2].month(now: now, locale: english))
  }

  func testCountsReadAsAPersonWouldSayThem() {
    let item = photo("20260309120000")
    XCTAssertEqual(DJICount([]).text, "0 photos")
    XCTAssertEqual(DJICount([item, item]).text, "2 photos")
    XCTAssertEqual(DJICount([item, panorama("001_0002", nil)]).text, "1 photo and 1 panorama")
    let video = DJIImportItem(
      kind: .video(DJIVideo(handle: 1, path: "DCIM/DJI_001/A.MP4", bytes: 1, seconds: 1)),
      captured: nil)
    let first = DJIPhoto(id: 1, listedBytes: 1, originalPath: "DCIM/DJI_001/A.DNG")
    let series = DJIImportItem(kind: .series(DJISeries(photos: [first, first])), captured: nil)
    XCTAssertEqual(DJICount([video, video]).text, "2 videos")
    XCTAssertEqual(DJICount([item, video, series]).text, "1 photo, 1 series and 1 video")
  }
}
