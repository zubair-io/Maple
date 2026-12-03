// BrowseNavigationTicketTests.swift — a navigation that waits before loading
// must not replace a folder picked during the wait.

import XCTest

@testable import MapleCore
@testable import MapleLibrary

@MainActor
final class BrowseNavigationTicketTests: XCTestCase {

  func testTicketStaysCurrentWithoutAnotherNavigation() {
    let vm = BrowseViewModel()
    let ticket = vm.beginNavigation()
    XCTAssertTrue(vm.isCurrent(ticket))
  }

  func testNavigationLeavesTheLoadAlreadyRunningInCharge() {
    let vm = BrowseViewModel()
    vm.beginLoadingPhotosFilter()
    let running = vm.loadGeneration
    let ticket = vm.beginNavigation()
    XCTAssertTrue(vm.isLoading)
    XCTAssertEqual(vm.loadGeneration, running)
    XCTAssertTrue(vm.isCurrent(ticket))
  }

  func testLaterNavigationWinsOverAnEarlierOne() {
    let vm = BrowseViewModel()
    let first = vm.beginNavigation()
    let second = vm.beginNavigation()
    XCTAssertFalse(vm.isCurrent(first))
    XCTAssertTrue(vm.isCurrent(second))
  }

  func testPhotosFilterAndClearInvalidateTheTicket() {
    let vm = BrowseViewModel()
    let beforePhotos = vm.beginNavigation()
    vm.beginLoadingPhotosFilter()
    XCTAssertFalse(vm.isCurrent(beforePhotos))

    let beforeClear = vm.beginNavigation()
    vm.clear()
    XCTAssertFalse(vm.isCurrent(beforeClear))
  }

  func testLocalFolderLoadedDuringTheWaitKeepsTheGrid() async throws {
    let folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-nav-ticket-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(
      at: folder.appendingPathComponent("child", isDirectory: true),
      withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let vm = BrowseViewModel()

    let waiting = vm.beginNavigation()
    await vm.loadFolder(url: folder)

    XCTAssertFalse(vm.isCurrent(waiting))
    XCTAssertEqual(vm.subfolders.map(\.lastPathComponent), ["child"])
  }

  func testAnAbandonedLoadEndsTheLoadingStateOnlyWhileItStillOwnsIt() {
    let vm = BrowseViewModel()
    let abandoned = vm.beginNavigation()
    vm.isLoading = true
    vm.finishAbandonedLoad(abandoned)
    XCTAssertFalse(vm.isLoading)

    let superseded = vm.beginNavigation()
    vm.beginLoadingPhotosFilter()
    vm.finishAbandonedLoad(superseded)
    XCTAssertTrue(vm.isLoading, "the newer load owns the loading state")
  }

  /// A host's navigation takes a ticket without starting a load on the model
  /// yet. An older navigation given up meanwhile must not end the loading
  /// state the newer one is now responsible for.
  func testAnAbandonedLoadLeavesTheLoadingStateToALaterNavigation() {
    let vm = BrowseViewModel()
    vm.beginLoadingPhotosFilter()
    let older = vm.beginNavigation()
    let newer = vm.beginNavigation()

    vm.finishAbandonedLoad(older)
    XCTAssertTrue(vm.isLoading, "the later navigation owns the loading state")

    vm.finishAbandonedLoad(newer)
    XCTAssertFalse(vm.isLoading)
  }
}
