// ThumbnailRetryTests — a visible grid or filmstrip cell retries an empty
// thumbnail a bounded number of times instead of staying grey until the
// user scrolls it away and back (#5735).

import XCTest

@testable import MapleCore
@testable import MapleRender

final class ThumbnailRetryTests: XCTestCase {
  private actor Attempts {
    private(set) var count = 0
    private(set) var slept: [Duration] = []
    func next() -> Int {
      count += 1
      return count
    }
    func sleep(_ delay: Duration) { slept.append(delay) }
  }

  func testEmptyResultIsRetriedUntilBytesArrive() async {
    let attempts = Attempts()
    let sleep: (Duration) async throws -> Void = { await attempts.sleep($0) }
    let result = await ThumbnailRetry.load(
      delays: [.seconds(1), .seconds(3), .seconds(9)], sleep: sleep
    ) { () async -> String? in
      await attempts.next() == 3 ? "thumbnail" : nil
    }
    XCTAssertEqual(result, "thumbnail")
    let count = await attempts.count
    let slept = await attempts.slept
    XCTAssertEqual(count, 3)
    XCTAssertEqual(slept, [.seconds(1), .seconds(3)])
  }

  func testRetriesStopAtTheBound() async {
    let attempts = Attempts()
    let sleep: (Duration) async throws -> Void = { await attempts.sleep($0) }
    let result = await ThumbnailRetry.load(delays: [.seconds(1), .seconds(3)], sleep: sleep) {
      () async -> String? in
      _ = await attempts.next()
      return nil
    }
    XCTAssertNil(result)
    let count = await attempts.count
    XCTAssertEqual(count, 3, "one load plus one retry per delay, never more")
  }

  func testFirstSuccessIsNotRetried() async {
    let attempts = Attempts()
    let sleep: (Duration) async throws -> Void = { await attempts.sleep($0) }
    let result = await ThumbnailRetry.load(sleep: sleep) { () async -> String? in
      _ = await attempts.next()
      return "thumbnail"
    }
    XCTAssertEqual(result, "thumbnail")
    let count = await attempts.count
    let slept = await attempts.slept
    XCTAssertEqual(count, 1)
    XCTAssertTrue(slept.isEmpty)
  }

  func testACellThatLeavesTheScreenStopsRetrying() async {
    let attempts = Attempts()
    let cell = Task {
      let sleep: (Duration) async throws -> Void = { delay in
        await attempts.sleep(delay)
        withUnsafeCurrentTask { $0?.cancel() }
        try Task.checkCancellation()
      }
      return await ThumbnailRetry.load(delays: [.seconds(1), .seconds(3)], sleep: sleep) {
        () async -> String? in
        _ = await attempts.next()
        return nil
      }
    }
    let result = await cell.value
    XCTAssertNil(result)
    let count = await attempts.count
    XCTAssertEqual(count, 1, "a cancelled cell makes no further attempts")
  }

  func testTheNetworkScheduleBacksOffThenKeepsAskingEveryThirtySeconds() {
    XCTAssertEqual(
      Array(ThumbnailRetry.networkDelays.prefix(7)),
      [
        .seconds(2), .seconds(6), .seconds(15), .seconds(30), .seconds(30), .seconds(30),
        .seconds(30),
      ])
  }

  func testASourceThatWaitsOnTheNetworkIsAskedMoreOften() {
    let remote = AssetRef(
      displayName: "a.cr2", hintExtension: "cr2", stableID: "remote-a",
      bytesProvider: { throw CancellationError() })
    let local = AssetRef(url: URL(fileURLWithPath: "/tmp/a.cr2"))
    let short = Array(ThumbnailRetry.delays.prefix(7))
    XCTAssertEqual(Array(ThumbnailRetry.schedule(for: local, from: nil).prefix(7)), short)
    XCTAssertEqual(
      Array(ThumbnailRetry.schedule(for: local, from: NetworkSource()).prefix(7)), short)
    XCTAssertEqual(Array(ThumbnailRetry.schedule(for: remote, from: nil).prefix(7)), short)
    XCTAssertEqual(Array(ThumbnailRetry.schedule(for: remote, from: SMBSource()).prefix(7)), short)
    XCTAssertEqual(
      Array(ThumbnailRetry.schedule(for: remote, from: NetworkSource()).prefix(5)),
      Array(ThumbnailRetry.networkDelays.prefix(5)))
    XCTAssertEqual(Array(ThumbnailRetry.schedule(for: .photoKit(localID: "x")).prefix(7)), short)
  }

  func testALocalPhotoIsRetriedLessAndLessOftenWhileOnScreen() {
    XCTAssertEqual(
      Array(ThumbnailRetry.delays.prefix(7)),
      [
        .seconds(2), .seconds(6), .seconds(30), .seconds(60), .seconds(120), .seconds(120),
        .seconds(120),
      ])
  }

  func testAPhotoThatFailsAndLaterSucceedsLooksUnavailableInBetween() async {
    let attempts = Attempts()
    var looks: [Bool] = []
    let attempt = { () async -> String? in await attempts.next() == 5 ? "thumbnail" : nil }
    let result = await ThumbnailRetry.load(
      sleep: { _ in },
      onEmpty: { looks.append(ThumbnailRetry.looksUnavailable(afterEmptyAnswers: $0)) },
      attempt)
    XCTAssertEqual(result, "thumbnail")
    XCTAssertEqual(looks, [false, false, true, true])
  }

  func testComingBackToTheAppOrTheNetworkEndsTheWait() async throws {
    let wake = RetryWake()
    let sleeper = Task { try await wake.sleep(for: .seconds(600)) }
    let waker = Task {
      while !Task.isCancelled {
        wake.wake()
        try await Task.sleep(for: .milliseconds(10))
      }
    }
    try await sleeper.value
    waker.cancel()
    let cancelled = Task { try await wake.sleep(for: .seconds(600)) }
    cancelled.cancel()
    let result = await cancelled.result
    XCTAssertThrowsError(try result.get())
  }

  private actor NetworkSource: ImageSource {
    nonisolated var thumbnailsWaitOnNetwork: Bool { true }
    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? { nil }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  func testAFileThatHasNoThumbnailIsAskedForOnce() {
    let audio = AssetRef(url: URL(fileURLWithPath: "/photos/memo.MP3"))
    XCTAssertTrue(Array(ThumbnailRetry.schedule(for: audio, from: nil).prefix(1)).isEmpty)
  }
}
