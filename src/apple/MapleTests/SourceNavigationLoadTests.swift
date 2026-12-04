import MapleCore
import XCTest

@testable import Maple

@MainActor
final class SourceNavigationLoadTests: XCTestCase {
  func testPhotosPreparationErrorStopsLoadingAndShowsTheError() async {
    let shell = AppShell()
    let model = shell.browseVM
    let load = shell.startPhotoKitLoad(filter: .all) {
      throw CocoaError(.fileReadNoPermission)
    }

    XCTAssertTrue(model.isLoading)
    await load.value

    XCTAssertFalse(model.isLoading)
    XCTAssertEqual((model.loadError as? CocoaError)?.code, .fileReadNoPermission)
  }

  func testCancelledPhotosPreparationStopsLoadingWithoutAnError() async {
    let shell = AppShell()
    let model = shell.browseVM
    let load = shell.startPhotoKitLoad(filter: .all) {
      throw CancellationError()
    }

    await load.value

    XCTAssertFalse(model.isLoading)
    XCTAssertNil(model.loadError)
  }

  func testStalePhotosPreparationErrorLeavesNewerLoadAlone() async {
    let shell = AppShell()
    let model = shell.browseVM
    let load = shell.startPhotoKitLoad(filter: .all) {
      model.beginLoadingFilesystemFolder()
      throw CocoaError(.fileReadNoPermission)
    }

    await load.value

    XCTAssertTrue(model.isLoading)
    XCTAssertNil(model.loadError)
  }

  func testStaleFolderBookmarkErrorLeavesNewerLoadAlone() async {
    let shell = AppShell()
    let model = shell.browseVM
    let folder = SavedFolder(
      path: "/unavailable/photos", displayName: "Photos", bookmark: Data(),
      lastOpened: Date())
    let load = shell.openSavedFolder(folder)
    model.beginLoadingPhotosFilter()

    await load.value

    XCTAssertTrue(model.isLoading)
    XCTAssertNil(model.loadError)
  }
}
