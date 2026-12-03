import XCTest

@testable import MapleLibraryUI

final class TrashBrowserGroupingTests: XCTestCase {
  private func row(_ path: String) -> TrashBrowserRow {
    TrashBrowserRow(
      id: path, displayName: (path as NSString).lastPathComponent, trashedDate: nil, size: 1,
      originalRelativePath: path)
  }

  func testRowsAreGroupedByTheFolderTheyWereTrashedFromWithTheRootFirst() {
    let groups = TrashBrowserGrouping.groups(
      for: [row("2024/Paris/b.dng"), row("top.dng"), row("2024/Paris/a.dng"), row("2023/x.dng")])

    XCTAssertEqual(groups.map(\.id), ["", "2023", "2024/Paris"])
    XCTAssertTrue(groups[0].isRoot)
    XCTAssertEqual(groups[2].rows.map(\.displayName), ["b.dng", "a.dng"], "rows keep their order")
  }

  func testFoldersOfTheSameNameUnderDifferentParentsStayApart() {
    let groups = TrashBrowserGrouping.groups(for: [row("2023/Paris/a.dng"), row("2024/Paris/a.dng")])

    XCTAssertEqual(groups.map(\.id), ["2023/Paris", "2024/Paris"])
    XCTAssertFalse(groups.contains(where: \.isRoot))
  }

  func testNoRowsMeansNoGroups() {
    XCTAssertEqual(TrashBrowserGrouping.groups(for: []), [])
  }

  /// A load that reports it has started, then waits to be released.
  @MainActor
  private func heldLoad(
    of loads: TrashBrowserLoads, listing: [TrashBrowserRow]
  ) async -> (result: Task<[TrashBrowserRow]?, Never>, release: () -> Void) {
    let (mayFinish, release) = AsyncStream<Void>.makeStream()
    let (started, noteStarted) = AsyncStream<Void>.makeStream()
    let result = Task { @MainActor in
      await loads.latest {
        noteStarted.yield()
        for await _ in mayFinish { break }
        return listing
      }
    }
    for await _ in started { break }
    return (result, { release.yield() })
  }

  @MainActor
  func testALoadThatFinishesAfterALaterOneDoesNotPublish() async {
    let loads = TrashBrowserLoads()
    let older = await heldLoad(of: loads, listing: [row("a.dng"), row("b.dng")])

    let newer = await loads.latest { [row("b.dng")] }
    older.release()
    let stale = await older.result.value

    XCTAssertEqual(newer?.map(\.id), ["b.dng"])
    XCTAssertNil(stale, "the older listing still holds a row the newer one no longer has")
  }

  @MainActor
  func testARowRemovedWhileTheListLoadsIsLeftOutOfWhatThatLoadPublishes() async {
    let loads = TrashBrowserLoads()
    let load = await heldLoad(of: loads, listing: [row("a.dng"), row("b.dng")])

    loads.noteRemoved(row("a.dng"))
    load.release()
    let published = await load.result.value

    XCTAssertEqual(published?.map(\.id), ["b.dng"], "the listing was taken before a.dng was restored")
  }

  @MainActor
  func testARowRemovedBeforeALoadBeginsIsListedAgainIfTheSourceStillHasIt() async {
    let loads = TrashBrowserLoads()
    _ = await loads.latest { [row("a.dng")] }
    loads.noteRemoved(row("a.dng"))

    let published = await loads.latest { [row("a.dng")] }

    XCTAssertEqual(published?.map(\.id), ["a.dng"])
  }

  @MainActor
  func testTheOnlyLoadPublishes() async {
    let published = await TrashBrowserLoads().latest { [row("a.dng")] }

    XCTAssertEqual(published?.map(\.id), ["a.dng"])
  }
}
