import XCTest

@testable import MapleCore
@testable import MapleLibrary

@MainActor
final class SourceRestoreRememberedFolderTests: XCTestCase {
  private var defaultsName = ""
  private var defaults: UserDefaults!
  private var root: URL!

  override func setUpWithError() throws {
    defaultsName = "SourceRestoreRememberedFolderTests-\(UUID().uuidString)"
    defaults = try XCTUnwrap(UserDefaults(suiteName: defaultsName))
    defaults.removePersistentDomain(forName: defaultsName)
    root = FileManager.default.temporaryDirectory
      .appendingPathComponent("SourceRestoreRememberedFolderTests-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
  }

  override func tearDown() {
    defaults.removePersistentDomain(forName: defaultsName)
    try? FileManager.default.removeItem(at: root)
  }

  private func unreachableDrive(named name: String = "Drive") throws -> Data {
    let folder = root.appendingPathComponent(name)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let bookmark = try SavedFolderBookmark.makeBookmark(for: folder)
    SourceSelectionStore.save(.filesystem(bookmark: bookmark), to: defaults)
    try FileManager.default.removeItem(at: folder)
    return bookmark
  }

  private func recorderThatShowsPhotos() -> SourceRestoreRecorder {
    let recorder = SourceRestoreRecorder()
    recorder.delaysEveryAction = false
    recorder.onAutoPick = { [defaults] in
      SourceSelectionStore.save(.photoKitFilter(.all), to: defaults!)
    }
    return recorder
  }

  func testUnreachableFolderIsRememberedInItsOwnSlotWhileTheFallbackIsShown() async throws {
    let bookmark = try unreachableDrive()
    let recorder = recorderThatShowsPhotos()
    await SourceRestore.run(recorder.actions, handle: SourceRestoreHandle(), defaults: defaults)

    XCTAssertEqual(recorder.calls, ["autoPick"])
    XCTAssertEqual(SourceSelectionStore.loadUnreachableFolder(from: defaults), bookmark)
    XCTAssertEqual(
      SourceSelectionStore.load(from: defaults), .photoKitFilter(.all),
      "the fallback is the last source, exactly as before")
  }

  func testTheSlotSurvivesAKillWhileTheFallbackIsStillLoading() async throws {
    let bookmark = try unreachableDrive()
    let recorder = SourceRestoreRecorder()
    let firstLaunch = Task { @MainActor in
      await SourceRestore.run(recorder.actions, handle: SourceRestoreHandle(), defaults: defaults)
    }
    for _ in 0..<1000 where !recorder.gate.isWaiting { await Task.yield() }
    XCTAssertTrue(recorder.gate.isWaiting)
    XCTAssertEqual(SourceSelectionStore.loadUnreachableFolder(from: defaults), bookmark)
    XCTAssertEqual(
      SourceSelectionStore.load(from: defaults), .filesystem(bookmark: bookmark),
      "nothing has overwritten the last source yet")
    firstLaunch.cancel()
    recorder.gate.open()
    await firstLaunch.value

    let relaunch = recorderThatShowsPhotos()
    await SourceRestore.run(relaunch.actions, handle: SourceRestoreHandle(), defaults: defaults)
    XCTAssertEqual(SourceSelectionStore.loadUnreachableFolder(from: defaults), bookmark)
  }

  func testSecondLaunchWithTheDriveStillAwayRestoresTheFallbackAndKeepsTheSlot() async throws {
    let bookmark = try unreachableDrive()
    await SourceRestore.run(
      recorderThatShowsPhotos().actions, handle: SourceRestoreHandle(), defaults: defaults)

    let second = SourceRestoreRecorder()
    second.delaysEveryAction = false
    await SourceRestore.run(second.actions, handle: SourceRestoreHandle(), defaults: defaults)
    XCTAssertEqual(second.calls, ["autoPick"], "Photos is never auto-loaded: falls back again")
    XCTAssertEqual(SourceSelectionStore.loadUnreachableFolder(from: defaults), bookmark)
  }

  func testPickingAnySourceYourselfClearsTheSlot() async throws {
    _ = try unreachableDrive()
    await SourceRestore.run(
      recorderThatShowsPhotos().actions, handle: SourceRestoreHandle(), defaults: defaults)
    XCTAssertNotNil(SourceSelectionStore.loadUnreachableFolder(from: defaults))

    let share = SMBCredentialStore.SavedShare(host: "nas", share: "photos", username: "me")
    SourceSelectionStore.save(.smb(share), to: defaults)

    XCTAssertNil(SourceSelectionStore.loadUnreachableFolder(from: defaults))
  }

  func testOverlappingRunsNeverReplaceTheSlotWithAnotherDeadFolder() async throws {
    let remembered = try unreachableDrive(named: "DriveA")
    let otherDead = try unreachableDrive(named: "DriveB")
    SourceSelectionStore.saveUnreachableFolder(remembered, to: defaults)
    XCTAssertEqual(
      SourceSelectionStore.load(from: defaults), .filesystem(bookmark: otherDead),
      "the last source is still an unavailable bookmark when both runs start")

    let first = SourceRestoreRecorder()
    let firstRun = Task { @MainActor in
      await SourceRestore.run(first.actions, handle: SourceRestoreHandle(), defaults: defaults)
    }
    for _ in 0..<1000 where !first.gate.isWaiting { await Task.yield() }
    XCTAssertTrue(first.gate.isWaiting, "the first fallback is still loading")
    let second = SourceRestoreRecorder()
    let secondRun = Task { @MainActor in
      await SourceRestore.run(second.actions, handle: SourceRestoreHandle(), defaults: defaults)
    }
    for _ in 0..<1000 where !second.gate.isWaiting { await Task.yield() }
    XCTAssertTrue(second.gate.isWaiting, "the second run started during the first")

    first.gate.open()
    second.gate.open()
    await firstRun.value
    await secondRun.value

    XCTAssertEqual(SourceSelectionStore.loadUnreachableFolder(from: defaults), remembered)
  }

  func testOnlyAPickFromOutsideTheRestoreClearsTheSlotWhileItIsSuspended() async throws {
    let bookmark = try unreachableDrive()
    let recorder = SourceRestoreRecorder()
    recorder.onAutoPick = { [defaults] in
      SourceSelectionStore.save(.photoKitFilter(.all), to: defaults!)
    }
    let run = Task { @MainActor in
      await SourceRestore.run(recorder.actions, handle: SourceRestoreHandle(), defaults: defaults)
    }
    for _ in 0..<1000 where !recorder.gate.isWaiting { await Task.yield() }
    XCTAssertEqual(
      SourceSelectionStore.load(from: defaults), .photoKitFilter(.all),
      "the restore saved the fallback")
    XCTAssertEqual(
      SourceSelectionStore.loadUnreachableFolder(from: defaults), bookmark,
      "a save from inside the restore leaves the slot")

    let picked = SMBCredentialStore.SavedShare(host: "nas", share: "photos", username: "me")
    SourceSelectionStore.save(.smb(picked), to: defaults)
    XCTAssertNil(
      SourceSelectionStore.loadUnreachableFolder(from: defaults),
      "a save from outside it clears the slot")
    recorder.gate.open()
    await run.value
  }

  func testReplayedLoadsRunAsPartOfTheRestoreLeaveTheSlot() async throws {
    let bookmark = try unreachableDrive()
    await SourceRestore.run(
      recorderThatShowsPhotos().actions, handle: SourceRestoreHandle(), defaults: defaults)

    SourceRestore.asRestore {
      SourceSelectionStore.save(.photoKit, to: defaults)
    }

    XCTAssertEqual(SourceSelectionStore.loadUnreachableFolder(from: defaults), bookmark)
  }

  func testRemovingTheSavedFolderDropsTheSlotSoItNeverReopens() async throws {
    let folder = root.appendingPathComponent("Drive")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let bookmark = try SavedFolderBookmark.makeBookmark(for: folder)
    SavedFolderStore.upsert(
      SavedFolder(
        path: folder.path, displayName: "Drive", bookmark: bookmark,
        lastOpened: Date(timeIntervalSince1970: 1_700_000_000)),
      into: defaults)
    SourceSelectionStore.save(.photoKitFilter(.all), to: defaults)
    SourceSelectionStore.saveUnreachableFolder(bookmark, to: defaults)

    SavedFolderStore.remove(path: folder.path, from: defaults)

    XCTAssertNil(SourceSelectionStore.loadUnreachableFolder(from: defaults))
    let recorder = SourceRestoreRecorder()
    recorder.delaysEveryAction = false
    await SourceRestore.run(recorder.actions, handle: SourceRestoreHandle(), defaults: defaults)
    XCTAssertEqual(recorder.calls, ["autoPick"], "the drive is back, but nothing opens it")
  }

  func testRemovingAnotherSavedFolderKeepsTheSlot() throws {
    let bookmark = try unreachableDrive()
    SavedFolderStore.upsert(
      SavedFolder(
        path: "/Volumes/Other", displayName: "Other", bookmark: Data([7]),
        lastOpened: Date(timeIntervalSince1970: 1_700_000_000)),
      into: defaults)
    SourceSelectionStore.saveUnreachableFolder(bookmark, to: defaults)

    SavedFolderStore.remove(path: "/Volumes/Other", from: defaults)

    XCTAssertEqual(SourceSelectionStore.loadUnreachableFolder(from: defaults), bookmark)
  }

  func testReturnedDriveIsRestoredAndTheSlotIsCleared() async throws {
    let folder = root.appendingPathComponent("Returning")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let bookmark = try SavedFolderBookmark.makeBookmark(for: folder)
    SourceSelectionStore.save(.photoKitFilter(.all), to: defaults)
    SourceSelectionStore.saveUnreachableFolder(bookmark, to: defaults)

    let recorder = SourceRestoreRecorder()
    recorder.delaysEveryAction = false
    await SourceRestore.run(recorder.actions, handle: SourceRestoreHandle(), defaults: defaults)

    XCTAssertEqual(recorder.calls, ["openFolder:Returning:\(bookmark.count)"])
    XCTAssertNil(SourceSelectionStore.loadUnreachableFolder(from: defaults))
    XCTAssertEqual(SourceSelectionStore.load(from: defaults), .filesystem(bookmark: bookmark))
  }

  func testSlotHoldingCorruptDataIsDroppedAndTheLastSourceRestores() async {
    SourceSelectionStore.save(.photoKitFilter(.all), to: defaults)
    SourceSelectionStore.saveUnreachableFolder(Data([1, 2, 3]), to: defaults)
    let recorder = SourceRestoreRecorder()
    recorder.delaysEveryAction = false
    await SourceRestore.run(recorder.actions, handle: SourceRestoreHandle(), defaults: defaults)

    XCTAssertNil(SourceSelectionStore.loadUnreachableFolder(from: defaults))
    XCTAssertEqual(recorder.calls, ["autoPick"])
  }
}
