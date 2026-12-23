import XCTest

@testable import MapleCore
@testable import MapleLibrary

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
}
