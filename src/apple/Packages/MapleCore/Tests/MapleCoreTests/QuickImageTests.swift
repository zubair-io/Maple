// A photo library that answers with a small copy first, late, twice or never
// (#6860).

import XCTest
import os

@testable import MapleRender

final class QuickImageTests: XCTestCase {
  private typealias Event = QuickImageRequest.Event<String>

  private final class Library: Sendable {
    let stopped = OSAllocatedUnfairLock(initialState: false)
    let answers: [(Duration, Event)]
    init(_ answers: [(Duration, Event)]) { self.answers = answers }

    func ask(patience: Duration) async -> (shown: [String], result: String?) {
      let shown = OSAllocatedUnfairLock(initialState: [String]())
      let result = await QuickImageRequest.run(patience: patience) { report in
        Task {
          for (delay, event) in self.answers {
            try await Task.sleep(for: delay)
            report(event)
          }
        }
        return { self.stopped.withLock { $0 = true } }
      } showStandIn: { image in
        shown.withLock { $0.append(image) }
      }
      return (shown.withLock { $0 }, result)
    }
  }

  func testTheSmallCopyIsShownBeforeTheFullOne() async {
    let answer = await Library([(.zero, .standIn("small")), (.zero, .final("full"))])
      .ask(patience: .seconds(10))
    XCTAssertEqual(answer.shown, ["small"])
    XCTAssertEqual(answer.result, "full")
  }

  func testALibraryThatOnlyEverHasTheSmallCopyIsGivenUp() async {
    let library = Library([(.zero, .standIn("small"))])
    let answer = await library.ask(patience: .milliseconds(100))
    XCTAssertEqual(answer.shown, ["small"])
    XCTAssertNil(answer.result)
    XCTAssertTrue(library.stopped.withLock { $0 })
  }

  func testADownloadThatKeepsMovingIsWaitedFor() async {
    let slow = (0..<8).map { _ in (Duration.milliseconds(100), Event.progress) }
    let answer = await Library(slow + [(.zero, .final("full"))]).ask(patience: .milliseconds(400))
    XCTAssertEqual(answer.result, "full")
  }

  func testLeavingStopsTheRequest() async {
    let library = Library([])
    let ask = Task { await library.ask(patience: .seconds(600)) }
    try? await Task.sleep(for: .milliseconds(50))
    ask.cancel()
    let answer = await ask.value
    XCTAssertNil(answer.result)
    XCTAssertTrue(library.stopped.withLock { $0 })
  }

  func testEveryCellSeesTheSmallCopyEvenOneThatJoinsLate() async {
    let gate = ThumbnailFetchGate(maxConcurrent: 1)
    let offered = expectation(description: "first cell saw it")
    let late = expectation(description: "late cell saw it")
    let release = AsyncStream<Void>.makeStream()
    let first = Task {
      await gate.fetch(key: "a", showStandIn: { _ in offered.fulfill() }) { offer in
        await offer(Data([1]))
        for await _ in release.stream {}
        return Data([2])
      }
    }
    await fulfillment(of: [offered], timeout: 5)
    let second = Task {
      await gate.fetch(key: "a", showStandIn: { _ in late.fulfill() }) { _ in nil }
    }
    await fulfillment(of: [late], timeout: 5)
    release.continuation.finish()
    let results = await [first.value, second.value]
    XCTAssertEqual(results, [Data([2]), Data([2])])
  }

  func testFetchesThatNeverEndLetTheNextOnesStart() async {
    let gate = ThumbnailFetchGate(maxConcurrent: 2, permitLimit: .milliseconds(50))
    let cancelled = expectation(description: "stuck fetches end once their cells have left")
    cancelled.expectedFulfillmentCount = 2
    let stuck = (0..<2).map { index in
      Task {
        await gate.fetch(key: "stuck-\(index)") {
          try? await Task.sleep(for: .seconds(600))
          cancelled.fulfill()
          return nil
        }
      }
    }
    try? await Task.sleep(for: .milliseconds(20))
    let next = await gate.fetch(key: "next") { Data([1]) }
    XCTAssertEqual(next, Data([1]))
    for cell in stuck { cell.cancel() }
    await fulfillment(of: [cancelled], timeout: 5)
  }

  func testALibraryThatNeverAcceptsTheRequestIsGivenUp() async {
    let release = DispatchSemaphore(value: 0)
    defer { release.signal() }
    let started = ContinuousClock.now
    let image: Int? = await QuickImageRequest.run(
      patience: .milliseconds(200),
      begin: { _ in
        release.wait()
        return {}
      }, showStandIn: { _ in })
    XCTAssertNil(image)
    XCTAssertLessThan(ContinuousClock.now - started, .seconds(5))
  }
}
