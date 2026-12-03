import XCTest

@testable import MapleCore
@testable import MapleLibrary

private actor HostListedSource: ImageSource {
  func images() async throws -> [ImageRef] { [] }
  func thumb(for ref: ImageRef) async throws -> Data? { nil }
  func preview(for ref: ImageRef) async throws -> Data? { nil }
  func rawBytes(for ref: ImageRef) async throws -> Data { Data() }
  func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
}

@MainActor
final class BrowseViewModelHostListingTests: XCTestCase {
  private struct Refused: Error {}

  private func asset(_ name: String) -> AssetRef {
    AssetRef(displayName: name, hintExtension: "dng", stableID: name, bytesProvider: { Data() })
  }

  func testAListingTheAppMadeIsPutOnTheGridWithItsFoldersAndSource() async {
    let browse = BrowseViewModel()
    let source = HostListedSource()
    let folder = URL(fileURLWithPath: "/library/2026")
    let before = browse.listingGeneration

    await browse.loadHostListing(from: source) {
      .init(assets: [self.asset("a.dng"), self.asset("b.dng")], subfolders: [folder])
    }

    XCTAssertEqual(browse.assets.map(\.displayName), ["a.dng", "b.dng"])
    XCTAssertEqual(browse.subfolders, [folder])
    XCTAssertTrue(browse.currentSource as? HostListedSource === source)
    XCTAssertNil(browse.loadError)
    XCTAssertNil(browse.currentFolderURL)
    XCTAssertFalse(browse.isLoading)
    XCTAssertEqual(browse.listingGeneration, before &+ 1)
  }

  func testAListingThatFinishesAfterALaterLoadBeganIsDropped() async {
    let browse = BrowseViewModel()
    let source = HostListedSource()
    let (firstMayFinish, release) = AsyncStream<Void>.makeStream()
    let (firstStarted, started) = AsyncStream<Void>.makeStream()

    let first = Task {
      await browse.loadHostListing(from: source) {
        started.finish()
        for await _ in firstMayFinish {}
        return .init(assets: [self.asset("stale.dng")])
      }
    }
    for await _ in firstStarted {}
    await browse.loadHostListing(from: source) { .init(assets: [self.asset("fresh.dng")]) }
    release.finish()
    await first.value

    XCTAssertEqual(browse.assets.map(\.displayName), ["fresh.dng"])
    XCTAssertFalse(browse.isLoading)
  }

  func testARefusedListingIsTheLoadErrorAndRetryRunsItAgain() async {
    let browse = BrowseViewModel()
    let source = HostListedSource()
    var attempts = 0

    await browse.loadHostListing(from: source) {
      attempts += 1
      if attempts == 1 { throw Refused() }
      return .init(assets: [self.asset("a.dng")])
    }
    XCTAssertTrue(browse.loadError is Refused)
    XCTAssertTrue(browse.assets.isEmpty)

    await browse.retryLastLoad()

    XCTAssertEqual(attempts, 2)
    XCTAssertNil(browse.loadError)
    XCTAssertEqual(browse.assets.map(\.displayName), ["a.dng"])
  }

  func testACancelledLoadWhoseListingAnswersAnywayLeavesWhatWasOnTheGrid() async {
    let browse = BrowseViewModel()
    let source = HostListedSource()
    await browse.loadHostListing(from: source) { .init(assets: [self.asset("a.dng")]) }
    let listed = browse.listingGeneration
    let (mayAnswer, release) = AsyncStream<Void>.makeStream()
    let (hasStarted, started) = AsyncStream<Void>.makeStream()

    let load = Task {
      await browse.loadHostListing(from: source) {
        started.finish()
        var waiting = mayAnswer.makeAsyncIterator()
        _ = await Task.detached { await waiting.next() }.value
        return .init(assets: [self.asset("ignored-the-cancel.dng")])
      }
    }
    for await _ in hasStarted {}
    load.cancel()
    release.finish()
    await load.value

    XCTAssertEqual(browse.assets.map(\.displayName), ["a.dng"])
    XCTAssertEqual(browse.listingGeneration, listed)
    XCTAssertNil(browse.loadError)
    XCTAssertFalse(browse.isLoading)
  }

  func testACancelledListingLeavesWhatWasOnTheGrid() async {
    let browse = BrowseViewModel()
    let source = HostListedSource()
    await browse.loadHostListing(from: source) { .init(assets: [self.asset("a.dng")]) }

    await browse.loadHostListing(from: source) { throw CancellationError() }

    XCTAssertNil(browse.loadError)
    XCTAssertEqual(browse.assets.map(\.displayName), ["a.dng"])
  }
}
