// ThumbnailOverdueWorkTests.swift — work that takes far longer than it should
// gives its place to the next photo and is not joined by a tile that comes
// back (#6860).

import XCTest

@testable import MapleFormats
@testable import MapleRender

final class ThumbnailOverdueWorkTests: XCTestCase {
  private actor Downloads {
    private(set) var running = 0
    private(set) var most = 0
    private(set) var begun = 0
    private(set) var cancelled = 0

    func never() async throws -> Data {
      running += 1
      begun += 1
      most = max(most, running)
      defer { running -= 1 }
      do {
        try await Task.sleep(for: .seconds(120))
      } catch {
        cancelled += 1
        throw error
      }
      return Data()
    }
  }

  private func original(_ downloads: Downloads) -> AssetRef {
    AssetRef(
      displayName: "slow.dng", hintExtension: "dng", stableID: "smb:slow-\(UUID().uuidString).dng",
      bytesProvider: { try await downloads.never() })
  }

  private func eventually(_ what: String, _ check: () async -> Bool) async {
    let deadline = ContinuousClock.now + .seconds(8)
    while ContinuousClock.now < deadline {
      if await check() { return }
      try? await Task.sleep(for: .milliseconds(10))
    }
    XCTFail("never happened: \(what)")
  }

  func testOnlySoManyOriginalsDownloadAtOnce() async throws {
    let loader = ThumbnailLoader(files: .system, slotLimit: .milliseconds(50))
    let downloads = Downloads()
    let tiles = (0..<3 * ThumbnailLoader.maxConcurrentDecodes).map { _ in
      Task { await loader.load(for: original(downloads), from: nil) }
    }
    defer { for tile in tiles { tile.cancel() } }
    try await Task.sleep(for: .seconds(1))
    let most = await downloads.most
    XCTAssertEqual(most, ThumbnailLoader.maxConcurrentDecodes)
  }

  func testAnOverdueDownloadNobodyWantsEndsAndIsNotJoined() async throws {
    let loader = ThumbnailLoader(
      files: .system, slotLimit: .milliseconds(50), longWorkLimit: .milliseconds(100))
    let downloads = Downloads()
    let asset = original(downloads)
    let first = Task { await loader.load(for: asset, from: nil) }
    await eventually("the download is overdue") { await !loader.overdueProducers.isEmpty }
    first.cancel()
    await eventually("it ends") { await downloads.cancelled == 1 }
    let second = Task { await loader.load(for: asset, from: nil) }
    await eventually("the tile scrolled back downloads afresh") { await downloads.begun == 2 }
    second.cancel()
  }

  func testAStuckDevelopLetsTheNextOneRun() async throws {
    let loader = ThumbnailLoader(files: .system, longWorkLimit: .milliseconds(200))
    let release = DispatchSemaphore(value: 0)
    let stuck = Task { try await loader.developOffSlot(priority: .standard) { release.wait() } }
    try await Task.sleep(for: .milliseconds(100))
    let next = expectation(description: "another develop runs")
    Task {
      try await loader.developOffSlot(priority: .standard) { next.fulfill() }
    }
    await fulfillment(of: [next], timeout: 5)
    release.signal()
    try await stuck.value
  }

  /// A disk that stops answering in the middle of a write.
  func testAStuckWriteLeavesOtherThumbnailsAnswering() async throws {
    let folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("stuck-write-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let (stuck, fine) = (
      folder.appendingPathComponent("stuck.dng"), folder.appendingPathComponent("fine.dng")
    )
    let cache = ThumbnailDiskCache()
    let release = DispatchSemaphore(value: 0)
    let write = Task {
      await cache.inTurn(for: stuck) {
        _ = try? await FileReads.run(stuck) { release.wait() }
      }
    }
    await eventually("the write has begun") { await !cache.lastWrites.isEmpty }
    let later = Task { await cache.storeThumbnailData(Data([2]), for: stuck) }
    await cache.storeThumbnailData(Data([1]), for: fine)
    let answered = await cache.thumbnailData(for: fine)
    XCTAssertEqual(answered, Data([1]))
    release.signal()
    await write.value
    await later.value
    let stored = await cache.thumbnailData(for: stuck)
    XCTAssertEqual(stored, Data([2]), "the later write came last")
    let waiting = await cache.lastWrites
    XCTAssertTrue(waiting.isEmpty)
  }
}
