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

  func testTheLineCountsFoldersPhotosAndTheirSize() async throws {
    let browse = BrowseViewModel()
    browse.assets = try folder(with: [1_000, 2_000])
    browse.subfolders = [URL(fileURLWithPath: "/library/2026/a")]

    await browse.loadListingFileFacts()

    XCTAssertEqual(browse.listingByteTotal, 3_000)
    let size = ByteCountFormatter.string(fromByteCount: 3_000, countStyle: .file)
    XCTAssertEqual(browse.summaryLine(shownCount: 2), "1 folder · 2 photos · \(size)")
  }

  func testAFilterShowsHowManyOfTheFolderAreLeft() throws {
    let browse = BrowseViewModel()
    browse.assets = try folder(with: [10, 10, 10])

    XCTAssertEqual(browse.summaryLine(shownCount: 1), "1 of 3 photos")
    XCTAssertEqual(browse.summaryLine(shownCount: 0), "No match in 3 photos")
  }

  func testAFilterStillReadingOrFailedClaimsNoResult() throws {
    let browse = BrowseViewModel()
    browse.assets = try folder(with: [10, 10, 10])

    browse.gridFilterLoading = true
    XCTAssertEqual(browse.summaryLine(shownCount: 0), "3 photos")
    browse.gridFilterLoading = false
    browse.gridFilterError = CocoaError(.fileReadUnknown)
    XCTAssertEqual(browse.summaryLine(shownCount: 0), "3 photos")
  }

  func testAFolderOfFoldersOnlyCountsItsFolders() {
    let browse = BrowseViewModel()
    browse.subfolders = ["a", "b", "c"].map { URL(fileURLWithPath: "/library/\($0)") }

    XCTAssertEqual(browse.summaryLine(shownCount: 0), "3 folders")
  }

  func testANewListingForgetsTheOldSize() async throws {
    let browse = BrowseViewModel()
    browse.assets = try folder(with: [500])
    await browse.loadListingFileFacts()
    XCTAssertEqual(browse.listingByteTotal, 500)

    browse.listingGeneration &+= 1

    XCTAssertNil(browse.listingByteTotal)
  }
}
