// An app that waits (for a sign-in, say) before loading one of its server
// folders asks afterwards whether it still may: a folder picked during the
// wait is not replaced (#6388).

import MapleConsumerCheck
import MapleLibrary
import XCTest

@MainActor
final class SecondAppNavigationTests: XCTestCase {
  func testAServerFolderThatWaitedForSignInDoesNotReplaceAFolderPickedMeanwhile() async throws {
    let source = SecondAppRemoteSource(account: "second.test/ada", photos: ["41": Data([1])])
    let local = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-consumer-check-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: local, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: local) }
    let browse = BrowseViewModel()

    let waiting = browse.beginNavigation()
    await browse.loadFolder(url: local)
    if browse.isCurrent(waiting) { await browse.loadSource(source) }

    XCTAssertEqual(browse.currentFolderURL, local, "the folder picked during the wait stays")

    let unopposed = browse.beginNavigation()
    if browse.isCurrent(unopposed) { await browse.loadSource(source) }
    XCTAssertEqual(browse.assets.map(\.stableID), ["41"])
  }
}
