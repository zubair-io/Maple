import XCTest

@testable import MapleCore
@testable import MapleLibrary
@testable import MapleSourcePhotos

@MainActor
final class BrowseViewModelSummaryTests: XCTestCase {
  private func folder(with sizes: [Int]) throws -> [AssetRef] {
    let dir = FileManager.default.temporaryDirectory
      .appendingPathComponent("summary-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
    return try sizes.enumerated().map { index, size in
      let url = dir.appendingPathComponent("IMG_\(index).jpg")
      try Data(count: size).write(to: url)
      return AssetRef(url: url)
    }
  }

  private func size(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
  }

  func testTheLineCountsPhotosAndTheirSize() async throws {
    let browse = BrowseViewModel()
    browse.assets = try folder(with: [1_000, 2_000])
    browse.subfolders = [URL(fileURLWithPath: "/library/2026/a")]
    XCTAssertEqual(browse.summaryLine(shown: browse.assets), "2 photos")

    await browse.loadListingFileFacts()

    XCTAssertEqual(browse.summaryLine(shown: browse.assets), "2 photos · \(size(3_000))")
  }

  func testAFilterShowsHowManyOfTheFolderAreLeftAndTheirSize() async throws {
    let browse = BrowseViewModel()
    browse.assets = try folder(with: [1_000, 2_000, 4_000])
    await browse.loadListingFileFacts()

    XCTAssertEqual(
      browse.summaryLine(shown: [browse.assets[1]]), "1 of 3 photos · \(size(2_000))")
    XCTAssertEqual(browse.summaryLine(shown: []), "No match in 3 photos")
  }

  func testAFilterStillReadingOrFailedClaimsNoResult() throws {
    let browse = BrowseViewModel()
    browse.assets = try folder(with: [10, 10, 10])

    browse.gridFilterLoading = true
    XCTAssertEqual(browse.summaryLine(shown: []), "3 photos")
    browse.gridFilterLoading = false
    browse.gridFilterError = CocoaError(.fileReadUnknown)
    XCTAssertEqual(browse.summaryLine(shown: []), "3 photos")
  }

  func testAFolderOfFoldersCountsThemAndThePhotosInside() {
    let browse = BrowseViewModel()
    XCTAssertEqual(browse.summaryLine(shown: []), "")
    browse.subfolders = ["a", "b", "c"].map { URL(fileURLWithPath: "/library/\($0)") }

    XCTAssertEqual(browse.summaryLine(shown: []), "3 folders")
    browse.photosInsideCount = 29
    XCTAssertEqual(browse.summaryLine(shown: []), "3 folders · 29 photos inside")
    browse.photosInsideCount = 0
    XCTAssertEqual(browse.summaryLine(shown: []), "3 folders")
  }

  func testANewListingForgetsTheOldSize() async throws {
    let browse = BrowseViewModel()
    browse.assets = try folder(with: [500])
    await browse.loadListingFileFacts()
    XCTAssertEqual(browse.summaryLine(shown: browse.assets), "1 photo · \(size(500))")

    browse.listingGeneration &+= 1

    XCTAssertEqual(browse.summaryLine(shown: browse.assets), "1 photo")
  }

  private func date(_ text: String) throws -> Date {
    try XCTUnwrap(ISO8601DateFormatter().date(from: "\(text)Z"))
  }

  func testTheLineEndsWithTheDaysOnceEveryDateIsKnown() throws {
    let browse = BrowseViewModel()
    let (first, last) = (try date("2026-03-07T09:00:00"), try date("2026-03-08T18:00:00"))
    let url = URL(fileURLWithPath: "/p/a.jpg")
    let dated = [first, last].map {
      AssetRef(url: url.appendingPathExtension("\($0.hashValue)"), captureDate: $0)
    }
    browse.assets = dated
    XCTAssertEqual(
      browse.summaryLine(shown: dated),
      "2 photos · \(BrowseViewModel.dateRange(from: first, to: last))")
    XCTAssertEqual(
      browse.summaryLine(shown: [dated[0]]),
      "1 of 2 photos · \(BrowseViewModel.dateRange(from: first, to: first))")

    browse.pagedPhotoKitSource = PhotoKitSource(
      sidecarOverride: AppSupportSidecarStore(root: FileManager.default.temporaryDirectory))
    XCTAssertEqual(browse.summaryLine(shown: dated), "2 photos")
    browse.pagedPhotoKitSource = nil

    browse.assets = dated + [AssetRef(url: url)]
    XCTAssertEqual(browse.summaryLine(shown: browse.assets), "3 photos")
  }

  /// Compared without spaces: how a range is spaced differs between OS versions.
  func testDateRangesFollowTheLocale() throws {
    func range(_ first: String, _ last: String, _ locale: String = "en_GB") throws -> String {
      BrowseViewModel.dateRange(
        from: try date(first), to: try date(last), locale: Locale(identifier: locale)
      )
      .replacingOccurrences(of: "\\s", with: "", options: .regularExpression)
    }
    XCTAssertEqual(try range("2026-03-07T09:00:00", "2026-03-07T23:59:00"), "7Mar")
    XCTAssertEqual(try range("2026-03-07T00:10:00", "2026-03-08T23:50:00"), "7–8Mar")
    XCTAssertEqual(try range("2026-03-30T09:00:00", "2026-04-02T09:00:00"), "30Mar–2Apr")
    XCTAssertEqual(
      try range("2025-12-30T09:00:00", "2026-01-02T09:00:00"), "30Dec2025–2Jan2026")
    XCTAssertEqual(try range("2026-03-07T09:00:00", "2026-03-08T09:00:00", "en_US"), "Mar7–8")
    XCTAssertEqual(try range("2026-03-07T09:00:00", "2026-03-08T09:00:00", "de_DE"), "7.–8.März")
  }
}
