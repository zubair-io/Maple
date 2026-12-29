import XCTest

@testable import MapleRender

/// Closing waits for the canvas's picture, and ends only the editor it was started for (#6872).
@MainActor
final class EditorCloseTests: XCTestCase {
  func testItFinishesOnceAfterTheHandoff() async {
    let close = EditorClose()
    var order: [String] = []
    let done = expectation(description: "closed")
    close.start(
      after: { order.append("picture") },
      then: {
        order.append("closed")
        done.fulfill()
      })
    close.start(after: { order.append("again") }, then: { order.append("closed again") })
    XCTAssertTrue(close.isUnderWay)
    await fulfillment(of: [done], timeout: 5)
    XCTAssertEqual(order, ["picture", "closed"])
    XCTAssertFalse(close.isUnderWay)
  }

  func testADroppedCloseNeverFinishes() async {
    let close = EditorClose()
    let picture = AsyncStream<Void>.makeStream()
    var closed: [String] = []
    let read = expectation(description: "the first picture was read")
    close.start(
      after: {
        for await _ in picture.stream {}
        read.fulfill()
      }, then: { closed.append("first") })
    close.drop()
    XCTAssertFalse(close.isUnderWay)

    // The next close, begun before the first one's picture is there.
    let next = AsyncStream<Void>.makeStream()
    let done = expectation(description: "closed")
    close.start(
      after: { for await _ in next.stream {} },
      then: {
        closed.append("second")
        done.fulfill()
      })
    picture.continuation.finish()
    await fulfillment(of: [read], timeout: 5)
    for _ in 0..<20 { await Task.yield() }
    XCTAssertEqual(closed, [])
    XCTAssertTrue(close.isUnderWay, "the first close ended the second")
    next.continuation.finish()
    await fulfillment(of: [done], timeout: 5)
    XCTAssertEqual(closed, ["second"])
  }
}
