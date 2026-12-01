import XCTest

@testable import MapleCore
@testable import MapleLibrary

final class SavedFolderBookmarkTests: XCTestCase {
  private var defaultsName = ""
  private var defaults: UserDefaults!
  private var root: URL!

  override func setUpWithError() throws {
    defaultsName = "SavedFolderBookmarkTests-\(UUID().uuidString)"
    defaults = try XCTUnwrap(UserDefaults(suiteName: defaultsName))
    defaults.removePersistentDomain(forName: defaultsName)
    root = FileManager.default.temporaryDirectory
      .appendingPathComponent("SavedFolderBookmarkTests-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
  }

  override func tearDown() {
    defaults.removePersistentDomain(forName: defaultsName)
    try? FileManager.default.removeItem(at: root)
  }

  private func makeFolder(named name: String) throws -> (url: URL, bookmark: Data) {
    let url = root.appendingPathComponent(name)
    try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
    return (url, try SavedFolderBookmark.makeBookmark(for: url))
  }

  private func remember(_ bookmark: Data, at url: URL) {
    SavedFolderStore.upsert(
      SavedFolder(
        path: url.path, displayName: url.lastPathComponent, bookmark: bookmark,
        lastOpened: Date(timeIntervalSince1970: 1_700_000_000)),
      into: defaults)
    SourceSelectionStore.save(.filesystem(bookmark: bookmark), to: defaults)
  }

  private func renameShoot(_ original: URL) throws -> URL {
    let renamed = root.appendingPathComponent("Shoot Renamed")
    try FileManager.default.moveItem(at: original, to: renamed)
    return renamed
  }

  func testRenamedFolderResolvesToNewLocationWithRefreshedBookmark() throws {
    let (original, oldBookmark) = try makeFolder(named: "Shoot")
    remember(oldBookmark, at: original)
    let renamed = try renameShoot(original)

    guard
      case .resolved(let url, let bookmark) = SavedFolderBookmark.resolve(
        oldBookmark, defaults: defaults)
    else { return XCTFail("a renamed folder still resolves through its bookmark") }

    XCTAssertEqual(url.resolvingSymlinksInPath().path, renamed.resolvingSymlinksInPath().path)
    XCTAssertNotEqual(bookmark, oldBookmark, "a stale bookmark is re-created from the resolved URL")
    guard
      case .resolved(_, let again) = SavedFolderBookmark.resolve(bookmark, defaults: defaults)
    else { return XCTFail("the refreshed bookmark resolves") }
    XCTAssertEqual(again, bookmark, "the refreshed bookmark is no longer stale")
  }

  func testStaleBookmarkIsPersistedInBothStoresKeepingTheSidebarIdentity() throws {
    let (original, oldBookmark) = try makeFolder(named: "Shoot")
    remember(oldBookmark, at: original)
    _ = try renameShoot(original)

    guard
      case .resolved(_, let fresh) = SavedFolderBookmark.resolve(oldBookmark, defaults: defaults)
    else { return XCTFail("a renamed folder still resolves through its bookmark") }

    XCTAssertNotEqual(fresh, oldBookmark)
    let saved = SavedFolderStore.load(from: defaults)
    XCTAssertEqual(saved.count, 1)
    XCTAssertEqual(saved.first?.bookmark, fresh)
    XCTAssertEqual(saved.first?.path, original.path, "the sidebar identifies the entry by its path")
    XCTAssertEqual(saved.first?.displayName, "Shoot")
    XCTAssertEqual(saved.first?.lastOpened, Date(timeIntervalSince1970: 1_700_000_000))
    XCTAssertEqual(SourceSelectionStore.load(from: defaults), .filesystem(bookmark: fresh))
  }

  func testStaleBookmarkLeavesUnrelatedSelectionAndFoldersAlone() throws {
    let (original, oldBookmark) = try makeFolder(named: "Shoot")
    let (otherURL, otherBookmark) = try makeFolder(named: "Other")
    remember(oldBookmark, at: original)
    SavedFolderStore.upsert(
      SavedFolder(
        path: otherURL.path, displayName: "Other", bookmark: otherBookmark,
        lastOpened: Date(timeIntervalSince1970: 1_600_000_000)),
      into: defaults)
    SourceSelectionStore.save(.photoKit, to: defaults)
    _ = try renameShoot(original)

    _ = SavedFolderBookmark.resolve(oldBookmark, defaults: defaults)

    XCTAssertEqual(SourceSelectionStore.load(from: defaults), .photoKit)
    XCTAssertEqual(
      SavedFolderStore.load(from: defaults).first { $0.path == otherURL.path }?.bookmark,
      otherBookmark)
  }

  func testCurrentBookmarkIsReturnedUnchangedAndStoresAreNotRewritten() throws {
    let (folder, bookmark) = try makeFolder(named: "Shoot")
    remember(bookmark, at: folder)
    let before = SavedFolderStore.load(from: defaults)

    guard
      case .resolved(let url, let returned) = SavedFolderBookmark.resolve(
        bookmark, defaults: defaults)
    else { return XCTFail("a present folder resolves") }

    XCTAssertEqual(url.resolvingSymlinksInPath().path, folder.resolvingSymlinksInPath().path)
    XCTAssertEqual(returned, bookmark)
    XCTAssertEqual(SavedFolderStore.load(from: defaults), before)
  }

  func testMissingFolderIsUnavailableNotInvalid() throws {
    let (folder, bookmark) = try makeFolder(named: "Gone")
    remember(bookmark, at: folder)
    try FileManager.default.removeItem(at: folder)

    XCTAssertEqual(SavedFolderBookmark.resolve(bookmark, defaults: defaults), .unavailable)
    XCTAssertEqual(SourceSelectionStore.load(from: defaults), .filesystem(bookmark: bookmark))
    XCTAssertEqual(SavedFolderStore.load(from: defaults).first?.bookmark, bookmark)
  }

  func testDataThatIsNotABookmarkIsInvalid() {
    let notABookmark = Data([1, 2, 3, 4, 5])
    XCTAssertEqual(SavedFolderBookmark.resolve(notABookmark, defaults: defaults), .invalid)
    XCTAssertEqual(SavedFolderBookmark.resolve(Data(), defaults: defaults), .invalid)
  }

  func testTruncatedRealBookmarkIsInvalid() throws {
    let (_, bookmark) = try makeFolder(named: "Shoot")
    let truncated = bookmark.prefix(bookmark.count / 2)

    XCTAssertEqual(SavedFolderBookmark.resolve(Data(truncated), defaults: defaults), .invalid)
  }

  func testUnattendedResolveStillFollowsARenamedFolderAndRefreshesIt() throws {
    let (original, oldBookmark) = try makeFolder(named: "Shoot")
    remember(oldBookmark, at: original)
    let renamed = try renameShoot(original)

    guard
      case .resolved(let url, let bookmark) = SavedFolderBookmark.resolve(
        oldBookmark, defaults: defaults, isUnattended: true)
    else { return XCTFail("an unattended resolve reaches a folder on a mounted volume") }

    XCTAssertEqual(url.resolvingSymlinksInPath().path, renamed.resolvingSymlinksInPath().path)
    XCTAssertNotEqual(bookmark, oldBookmark)
    XCTAssertEqual(SourceSelectionStore.load(from: defaults), .filesystem(bookmark: bookmark))
  }

  func testFailedRefreshKeepsTheOldBookmarkAndTheStoredCopies() throws {
    let (original, oldBookmark) = try makeFolder(named: "Shoot")
    remember(oldBookmark, at: original)
    let renamed = try renameShoot(original)

    let resolution = SavedFolderBookmark.resolve(
      oldBookmark, defaults: defaults, refresh: { _ in nil })

    guard case .resolved(let url, let bookmark) = resolution
    else { return XCTFail("a renamed folder still resolves through its bookmark") }
    XCTAssertEqual(url.resolvingSymlinksInPath().path, renamed.resolvingSymlinksInPath().path)
    XCTAssertEqual(bookmark, oldBookmark)
    XCTAssertEqual(SavedFolderStore.load(from: defaults).first?.bookmark, oldBookmark)
    XCTAssertEqual(SourceSelectionStore.load(from: defaults), .filesystem(bookmark: oldBookmark))
  }

  func testScopedBookmarkForAPickedFolderResolvesBackToIt() throws {
    let url = root.appendingPathComponent("Picked")
    try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
    let bookmark = try SavedFolderBookmark.makeScopedBookmark(for: url)

    guard case .resolved(let resolved, _) = SavedFolderBookmark.resolve(bookmark, defaults: defaults)
    else { return XCTFail("a bookmark made without opening a FilesystemSource still resolves") }
    XCTAssertEqual(resolved.resolvingSymlinksInPath().path, url.resolvingSymlinksInPath().path)
  }
}
