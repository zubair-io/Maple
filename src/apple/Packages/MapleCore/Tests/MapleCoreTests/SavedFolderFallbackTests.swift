import XCTest

@testable import MapleCore
@testable import MapleLibrary

@MainActor
final class SavedFolderFallbackTests: XCTestCase {
  private var defaultsName = ""
  private var defaults: UserDefaults!
  private var root: URL!

  override func setUpWithError() throws {
    defaultsName = "SavedFolderFallbackTests-\(UUID().uuidString)"
    defaults = try XCTUnwrap(UserDefaults(suiteName: defaultsName))
    defaults.removePersistentDomain(forName: defaultsName)
    root = FileManager.default.temporaryDirectory
      .appendingPathComponent("SavedFolderFallbackTests-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
  }

  override func tearDown() {
    defaults.removePersistentDomain(forName: defaultsName)
    try? FileManager.default.removeItem(at: root)
  }

  private func saveFolder(
    named name: String, openedAt seconds: TimeInterval, present: Bool = true
  ) throws -> SavedFolder {
    let url = root.appendingPathComponent(name)
    try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
    let bookmark = try SavedFolderBookmark.makeBookmark(for: url)
    let folder = SavedFolder(
      path: url.path, displayName: name, bookmark: bookmark,
      lastOpened: Date(timeIntervalSince1970: seconds))
    SavedFolderStore.upsert(folder, into: defaults)
    if !present { try FileManager.default.removeItem(at: url) }
    return folder
  }

  private func saveCorruptFolder(openedAt seconds: TimeInterval) -> SavedFolder {
    let folder = SavedFolder(
      path: "/Volumes/Broken", displayName: "Broken", bookmark: Data([1, 2, 3]),
      lastOpened: Date(timeIntervalSince1970: seconds))
    SavedFolderStore.upsert(folder, into: defaults)
    return folder
  }

  private func choice() -> LaunchFallbackChoice {
    SourceRestore.launchFallbackChoice(defaults: defaults)
  }

  func testAnUnavailableFolderIsSkippedAndPhotosOpensInstead() throws {
    _ = try saveFolder(named: "Drive", openedAt: 2000, present: false)

    XCTAssertEqual(choice(), .photos)
  }

  func testAnOlderUsableFolderIsChosenWhenTheNewestIsUnavailable() throws {
    let usable = try saveFolder(named: "Usable", openedAt: 1000)
    _ = try saveFolder(named: "Gone", openedAt: 2000, present: false)

    XCTAssertEqual(choice(), .folder(usable))
  }

  func testACorruptBookmarkIsSkippedToo() throws {
    _ = saveCorruptFolder(openedAt: 2000)
    let usable = try saveFolder(named: "Usable", openedAt: 1000)

    XCTAssertEqual(choice(), .folder(usable))
    SavedFolderStore.remove(path: usable.path, from: defaults)
    XCTAssertEqual(choice(), .photos, "no permission error at launch: it falls through")
  }

  func testSkippingRewritesAndDeletesNothing() throws {
    let gone = try saveFolder(named: "Gone", openedAt: 2000, present: false)
    let corrupt = saveCorruptFolder(openedAt: 1000)

    _ = choice()

    XCTAssertEqual(Set(SavedFolderStore.load(from: defaults)), [gone, corrupt])
  }

  func testTheMostRecentlyOpenedUsableFolderWinsOverAlphabeticalOrder() throws {
    _ = try saveFolder(named: "Apple", openedAt: 1000)
    let mango = try saveFolder(named: "Mango", openedAt: 3000)
    _ = try saveFolder(named: "Zebra", openedAt: 2000)

    XCTAssertEqual(choice(), .folder(mango))
  }

  func testWithNoSavedFoldersTheOrderEndsAtPhotos() {
    XCTAssertEqual(choice(), .photos)
  }

  func testTheDriveGoingAwayAndComingBackKeepsTheRememberedSourceAndRestoresIt() async throws {
    let drive = try saveFolder(named: "Drive", openedAt: 2000)
    SourceSelectionStore.save(.filesystem(bookmark: drive.bookmark), to: defaults)
    let url = URL(fileURLWithPath: drive.path)
    try FileManager.default.removeItem(at: url)

    let away = SourceRestoreRecorder()
    away.delaysEveryAction = false
    var awayActions = away.actions
    awayActions.autoPickInitialSource = { [defaults] in
      let picked = SourceRestore.launchFallbackChoice(defaults: defaults!)
      await away.record(picked == .photos ? "photos" : "other")
    }
    await SourceRestore.run(awayActions, handle: SourceRestoreHandle(), defaults: defaults)

    XCTAssertEqual(away.calls, ["photos"])
    XCTAssertEqual(SourceSelectionStore.loadUnreachableFolder(from: defaults), drive.bookmark)
    XCTAssertEqual(SavedFolderStore.load(from: defaults), [drive])

    try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
    let back = SourceRestoreRecorder()
    back.delaysEveryAction = false
    await SourceRestore.run(back.actions, handle: SourceRestoreHandle(), defaults: defaults)

    XCTAssertEqual(back.calls.count, 1)
    XCTAssertTrue(back.calls[0].hasPrefix("openFolder:Drive:"), "\(back.calls)")
    XCTAssertNil(SourceSelectionStore.loadUnreachableFolder(from: defaults))
  }
}
