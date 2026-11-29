import XCTest

@testable import MapleCore

@MainActor
final class SourceRestoreFolderTests: XCTestCase {
  private var defaultsName = ""
  private var defaults: UserDefaults!
  private var root: URL!

  override func setUpWithError() throws {
    defaultsName = "SourceRestoreFolderTests-\(UUID().uuidString)"
    defaults = try XCTUnwrap(UserDefaults(suiteName: defaultsName))
    defaults.removePersistentDomain(forName: defaultsName)
    root = FileManager.default.temporaryDirectory
      .appendingPathComponent("SourceRestoreFolderTests-\(UUID().uuidString)")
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

  private func restore(_ recorder: SourceRestoreRecorder) async {
    recorder.delaysEveryAction = false
    await SourceRestore.run(recorder.actions, handle: SourceRestoreHandle(), defaults: defaults)
  }

  func testRefreshedBookmarkOfAMovedFolderReachesTheFolderLoad() async throws {
    let (original, oldBookmark) = try makeFolder(named: "Shoot")
    SourceSelectionStore.save(.filesystem(bookmark: oldBookmark), to: defaults)
    try FileManager.default.moveItem(
      at: original, to: root.appendingPathComponent("Shoot Renamed"))
    let recorder = SourceRestoreRecorder()
    await restore(recorder)

    guard case .filesystem(let saved)? = SourceSelectionStore.load(from: defaults)
    else { return XCTFail("the folder stays the remembered source") }
    XCTAssertNotEqual(saved, oldBookmark)
    XCTAssertEqual(recorder.calls, ["openFolder:Shoot Renamed:\(saved.count)"])
  }

  func testCorruptBookmarkIsForgottenBeforeFallingBack() async {
    SourceSelectionStore.save(.filesystem(bookmark: Data([9, 9, 9])), to: defaults)
    let recorder = SourceRestoreRecorder()
    await restore(recorder)

    XCTAssertEqual(recorder.calls, ["autoPick"])
    XCTAssertNil(SourceSelectionStore.load(from: defaults))
  }

  func testSourcePickedWhileCloudAccessIsBeingCheckedSurvives() async throws {
    let server = try XCTUnwrap(URL(string: "https://maple.example"))
    SourceSelectionStore.save(
      .cloudLibrary(serverID: server, folderID: "lib", libraryPath: "/photos"), to: defaults)
    let recorder = SourceRestoreRecorder()
    recorder.delaysEveryAction = false
    recorder.cloudAccess = false
    let gate = SourceRestoreGate()
    recorder.cloudAccessGate = gate
    let run = Task { @MainActor in
      await SourceRestore.run(recorder.actions, handle: SourceRestoreHandle(), defaults: defaults)
    }
    for _ in 0..<1000 where !gate.isWaiting { await Task.yield() }
    XCTAssertTrue(gate.isWaiting)

    let picked = SourceSelection.smb(.init(host: "nas", share: "photos", username: "me"))
    SourceSelectionStore.save(picked, to: defaults)
    gate.open()
    await run.value

    XCTAssertEqual(SourceSelectionStore.load(from: defaults), picked)
  }
}
