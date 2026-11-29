import XCTest

@testable import MapleCore

@MainActor
final class SourceRestoreTests: XCTestCase {
  private var defaultsName = ""
  private var defaults: UserDefaults!
  private var root: URL!

  override func setUpWithError() throws {
    defaultsName = "SourceRestoreTests-\(UUID().uuidString)"
    defaults = try XCTUnwrap(UserDefaults(suiteName: defaultsName))
    defaults.removePersistentDomain(forName: defaultsName)
    root = FileManager.default.temporaryDirectory
      .appendingPathComponent("SourceRestoreTests-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
  }

  override func tearDown() {
    defaults.removePersistentDomain(forName: defaultsName)
    try? FileManager.default.removeItem(at: root)
  }

  private func yieldUntil(_ condition: () -> Bool) async {
    for _ in 0..<1000 where !condition() { await Task.yield() }
  }

  private func assertRunWaitsForTheLoad(
    _ recorder: SourceRestoreRecorder, file: StaticString = #filePath, line: UInt = #line
  ) async {
    var finished = false
    let run = Task { @MainActor in
      await SourceRestore.run(
        recorder.actions, handle: SourceRestoreHandle(), defaults: defaults,
        queuedOpenWait: .seconds(3600))
      finished = true
    }
    await yieldUntil { recorder.gate.isWaiting }
    XCTAssertTrue(recorder.gate.isWaiting, "the load started", file: file, line: line)
    XCTAssertFalse(
      finished, "startup must not finish while the load is still running", file: file, line: line)
    recorder.gate.open()
    await run.value
    XCTAssertTrue(finished, file: file, line: line)
  }

  private func makeFolder(named name: String) throws -> (url: URL, bookmark: Data) {
    let url = root.appendingPathComponent(name)
    try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
    return (url, try SavedFolderBookmark.makeBookmark(for: url))
  }

  private let share = SMBCredentialStore.SavedShare(host: "nas", share: "photos", username: "me")

  func testNoSavedSelectionWaitsForTheFallbackSource() async {
    let recorder = SourceRestoreRecorder()
    await assertRunWaitsForTheLoad(recorder)
    XCTAssertEqual(recorder.calls, ["autoPick"])
  }

  func testSavedFolderWaitsForTheFolderLoad() async throws {
    let (_, bookmark) = try makeFolder(named: "Shoot")
    SourceSelectionStore.save(.filesystem(bookmark: bookmark), to: defaults)
    let recorder = SourceRestoreRecorder()
    await assertRunWaitsForTheLoad(recorder)
    XCTAssertEqual(recorder.calls, ["openFolder:Shoot:\(bookmark.count)"])
  }

  func testSavedSMBShareWaitsForTheConnection() async {
    SourceSelectionStore.save(.smb(share), to: defaults)
    let recorder = SourceRestoreRecorder()
    await assertRunWaitsForTheLoad(recorder)
    XCTAssertEqual(recorder.calls, ["connectSMB:nas"])
  }

  func testSavedCloudLibraryWaitsForTheLibraryLoad() async throws {
    let server = try XCTUnwrap(URL(string: "https://maple.example"))
    SourceSelectionStore.save(
      .cloudLibrary(serverID: server, folderID: "lib", libraryPath: "/photos"), to: defaults)
    let recorder = SourceRestoreRecorder()
    await assertRunWaitsForTheLoad(recorder)
    XCTAssertEqual(recorder.calls, ["loadCloudLibrary:lib:/photos"])
  }

  func testCloudLibraryTheMemberLostAccessToFallsBackToTheTimeline() async throws {
    let server = try XCTUnwrap(URL(string: "https://maple.example"))
    SourceSelectionStore.save(
      .cloudLibrary(serverID: server, folderID: "lib", libraryPath: "/photos"), to: defaults)
    let recorder = SourceRestoreRecorder()
    recorder.cloudAccess = false
    await assertRunWaitsForTheLoad(recorder)
    XCTAssertEqual(recorder.calls, ["timeline"])
    XCTAssertNil(SourceSelectionStore.load(from: defaults))
  }

  func testPhotosSelectionIsNotAutoLoadedAndFallsBack() async {
    SourceSelectionStore.save(.photoKit, to: defaults)
    let recorder = SourceRestoreRecorder()
    await assertRunWaitsForTheLoad(recorder)
    XCTAssertEqual(recorder.calls, ["autoPick"])
  }
}
