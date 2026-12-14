// Ranked hand-off on `BoundedAsyncSemaphore` and the grids' shown set (#6464).

import XCTest

@testable import MapleCore
@testable import MapleFormats
@testable import MapleRender

final class GridLoadingRankTests: XCTestCase {
  private actor GrantLog {
    private(set) var labels: [String] = []
    func record(_ label: String) { labels.append(label) }
  }

  private func enqueue(
    _ label: String, rankKey: String?, on semaphore: BoundedAsyncSemaphore, log: GrantLog
  ) async -> Task<Void, Error> {
    let queuedBefore = await semaphore.queuedCount
    let task = Task {
      try await semaphore.acquire(rankKey: rankKey)
      await log.record(label)
      await semaphore.release()
    }
    let queued = await semaphore.waitForQueue(atLeast: queuedBefore + 1)
    XCTAssertTrue(queued, "\(label) never reached the waiter queue")
    return task
  }

  private func grants(
    ranks: [String: Int]?, queue: [(label: String, rankKey: String?)]
  ) async throws -> [String] {
    let ranker: (@Sendable (String) -> Int?)? = ranks.map { table in { table[$0] } }
    let semaphore = BoundedAsyncSemaphore(value: 1, ranker: ranker)
    let log = GrantLog()
    try await semaphore.acquire()
    var waiters: [Task<Void, Error>] = []
    for entry in queue {
      waiters.append(await enqueue(entry.label, rankKey: entry.rankKey, on: semaphore, log: log))
    }
    await semaphore.release()
    for waiter in waiters { try await waiter.value }
    return await log.labels
  }

  func test_bestRankedWaiterGoesFirstThenUnrankedInArrivalOrder() async throws {
    let labels = try await grants(
      ranks: ["a": 2, "b": 0, "c": 1],
      queue: [("u1", nil), ("a", "a"), ("u2", "gone"), ("b", "b"), ("c", "c")])
    XCTAssertEqual(labels, ["b", "c", "a", "u1", "u2"])
  }

  func test_equalRanksKeepArrivalOrder() async throws {
    let labels = try await grants(
      ranks: ["x": 0], queue: [("first", "x"), ("second", "x"), ("third", "x")])
    XCTAssertEqual(labels, ["first", "second", "third"])
  }

  func test_withoutRankerTheLaneStaysFirstInFirstOut() async throws {
    let labels = try await grants(
      ranks: nil, queue: [("a", "a"), ("b", "b"), ("c", nil)])
    XCTAssertEqual(labels, ["a", "b", "c"])
  }

  func test_shownSetRanksByBestViewAndMatchesDecodeKeys() {
    let wanted = ThumbnailWantedSet()
    let gridA = UUID()
    let gridB = UUID()
    wanted.publish(
      [.init(id: "p1", path: "/f/p1.dng"), .init(id: "smb:host:p2", path: nil)], for: gridA)
    wanted.publish([.init(id: "p3", path: "/f/p3.dng"), .init(id: "p1", path: "/f/p1.dng")], for: gridB)

    XCTAssertEqual(wanted.rank(forPath: "/f/p1.dng"), 0)
    XCTAssertEqual(wanted.rank(forPath: "/f/p3.dng"), 0)
    XCTAssertEqual(wanted.rank(forDecodeKey: "p1:developed:3"), 0)
    XCTAssertEqual(wanted.rank(forDecodeKey: "camera:p1:source:abc"), 0)
    XCTAssertEqual(wanted.rank(forDecodeKey: "smb:host:p2:revision-floor:4"), 1)
    XCTAssertNil(wanted.rank(forDecodeKey: "p10"))
    XCTAssertNil(wanted.rank(forDecodeKey: "smb:host"))

    wanted.drop(view: gridB)
    XCTAssertNil(wanted.rank(forPath: "/f/p3.dng"))
    XCTAssertEqual(wanted.rank(forDecodeKey: "p1"), 0)
    wanted.drop(view: gridA)
    XCTAssertFalse(wanted.isShown(decodeKey: "p1"))
  }
}
