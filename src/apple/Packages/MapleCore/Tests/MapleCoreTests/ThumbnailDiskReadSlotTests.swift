// ThumbnailDiskReadSlotTests — #6284: saved thumbnails are read from disk at
// most four at a time, a read waiting its turn gives up when its tile is
// scrolled away, Preview's read goes ahead of waiting grid reads, and an
// in-memory hit never waits.

import Foundation
import XCTest
import os

@testable import MapleCore
@testable import MapleFormats

final class ThumbnailDiskReadSlotTests: XCTestCase {

  private var folder: URL!
  private var heldSlots = 0

  override func setUp() async throws {
    folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("maple-thumb-slots-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  }

  override func tearDown() async throws {
    await releaseHeldSlots()
    try? FileManager.default.removeItem(at: folder)
  }

  func testADiskReadWaitsForAFreeSlot() async throws {
    let asset = try writeSavedThumbnail(named: "waits.png", bytes: Data([7, 7, 7]))
    try await holdEveryDiskReadSlot()

    let read = Task { await ThumbnailDiskCache.shared.cachedThumbnail(for: asset)?.data }
    let queued = await ThumbnailDiskCache.diskReadSlots.waitForQueue(atLeast: 1)
    await releaseHeldSlots()

    XCTAssertTrue(queued, "the fifth disk read must wait for a slot")
    let data = await read.value
    XCTAssertEqual(data, Data([7, 7, 7]))
  }

  func testAWaitingReadGivesUpWhenItsTileIsScrolledAway() async throws {
    let asset = try writeSavedThumbnail(named: "cancelled.png", bytes: Data([8, 8, 8]))
    try await holdEveryDiskReadSlot()

    let read = Task { await ThumbnailDiskCache.shared.cachedThumbnail(for: asset) }
    let queued = await ThumbnailDiskCache.diskReadSlots.waitForQueue(atLeast: 1)
    read.cancel()
    let hit = await read.value
    await releaseHeldSlots()

    XCTAssertTrue(queued)
    XCTAssertNil(hit, "a read cancelled while waiting must not reach the disk")
    let later = await ThumbnailDiskCache.shared.cachedThumbnail(for: asset)
    XCTAssertEqual(later?.data, Data([8, 8, 8]), "the cancelled read left nothing behind")
  }

  func testAnInMemoryHitDoesNotWaitForASlot() async throws {
    let asset = try writeSavedThumbnail(named: "memory.png", bytes: Data([9, 9, 9]))
    let first = await ThumbnailDiskCache.shared.cachedThumbnail(for: asset)
    XCTAssertEqual(first?.data, Data([9, 9, 9]))
    try await holdEveryDiskReadSlot()

    let hit = Task { await ThumbnailDiskCache.shared.cachedThumbnail(for: asset)?.data }
    let finishedWhileSlotsHeld = await Self.finishes(hit, within: .seconds(10))
    await releaseHeldSlots()

    XCTAssertTrue(finishedWhileSlotsHeld, "a memory hit must not wait behind disk reads")
    let data = await hit.value
    XCTAssertEqual(data, Data([9, 9, 9]))
  }

  func testAnInteractiveReadGoesAheadOfWaitingGridReads() async throws {
    let gridAsset = try writeSavedThumbnail(named: "grid.png", bytes: Data([4]))
    let previewAsset = try writeSavedThumbnail(named: "preview.png", bytes: Data([5]))
    try await holdEveryDiskReadSlot()
    let finished = OSAllocatedUnfairLock(initialState: [String]())

    let grid = Task {
      _ = await ThumbnailDiskCache.shared.cachedThumbnail(for: gridAsset)
      finished.withLock { $0.append("grid") }
    }
    let gridQueued = await ThumbnailDiskCache.diskReadSlots.waitForQueue(atLeast: 1)
    let preview = Task {
      _ = await ThumbnailDiskCache.shared.cachedThumbnail(for: previewAsset, priority: .interactive)
      finished.withLock { $0.append("preview") }
    }
    let bothQueued = await ThumbnailDiskCache.diskReadSlots.waitForQueue(atLeast: 2)
    await ThumbnailDiskCache.diskReadSlots.release()
    heldSlots -= 1
    await preview.value
    await grid.value
    await releaseHeldSlots()

    XCTAssertTrue(gridQueued && bothQueued)
    XCTAssertEqual(finished.withLock { $0 }, ["preview", "grid"])
  }

  private static func finishes<T>(_ task: Task<T, Never>, within limit: Duration) async -> Bool {
    await withTaskGroup(of: Bool.self) { group in
      group.addTask {
        _ = await task.value
        return true
      }
      group.addTask {
        try? await Task.sleep(for: limit)
        return false
      }
      let first = await group.next() ?? false
      group.cancelAll()
      if !first { task.cancel() }
      return first
    }
  }

  private func holdEveryDiskReadSlot() async throws {
    for _ in 0..<4 {
      try await ThumbnailDiskCache.diskReadSlots.acquire()
      heldSlots += 1
    }
  }

  private func releaseHeldSlots() async {
    while heldSlots > 0 {
      await ThumbnailDiskCache.diskReadSlots.release()
      heldSlots -= 1
    }
  }

  private func writeSavedThumbnail(named name: String, bytes: Data) throws -> URL {
    let asset = folder.appendingPathComponent(name)
    try Data([1, 2, 3]).write(to: asset)
    let thumb = MapleSidecarPaths.thumbURL(for: asset)
    try FileManager.default.createDirectory(
      at: thumb.deletingLastPathComponent(), withIntermediateDirectories: true)
    try bytes.write(to: thumb)
    LocalDerivativeSourceStamp.record(thumb, for: asset)
    return asset
  }
}
