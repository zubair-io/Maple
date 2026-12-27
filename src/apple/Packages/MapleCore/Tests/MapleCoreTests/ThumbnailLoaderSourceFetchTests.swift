// A thumbnail from a source that waits on the network is a small read: it
// must not queue behind the on-device decode gate, and a failure to reach the
// source must not turn into a read of the whole original.

import XCTest

@testable import MapleCore
@testable import MapleFormats
@testable import MapleRender

final class ThumbnailLoaderSourceFetchTests: XCTestCase {
  private actor ConcurrencyProbe {
    private(set) var started = 0
    private var waiting: [CheckedContinuation<Void, Never>] = []

    func enter() async {
      started += 1
      await withCheckedContinuation { waiting.append($0) }
    }

    func releaseAll() {
      for waiter in waiting { waiter.resume() }
      waiting.removeAll()
    }
  }

  private actor HeldSource: ImageSource {
    let probe = ConcurrencyProbe()
    nonisolated let thumbnailsWaitOnNetwork: Bool

    init(waitsOnNetwork: Bool) {
      thumbnailsWaitOnNetwork = waitsOnNetwork
    }

    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? {
      await probe.enter()
      return Data([0x01])
    }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  private actor FailingSource: ImageSource {
    let failure: any Error & Sendable
    nonisolated var thumbnailsWaitOnNetwork: Bool { true }

    init(failure: any Error & Sendable) {
      self.failure = failure
    }

    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? { throw failure }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw failure }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  private actor EmptySource: ImageSource {
    private(set) var thumbRequests = 0
    nonisolated var thumbnailsWaitOnNetwork: Bool { true }

    func images() async throws -> [ImageRef] { [] }
    func thumb(for ref: ImageRef) async throws -> Data? {
      thumbRequests += 1
      return nil
    }
    func preview(for ref: ImageRef) async throws -> Data? { nil }
    func rawBytes(for ref: ImageRef) async throws -> Data { throw CancellationError() }
    func writeXMP(_ sidecar: Sidecar, for ref: ImageRef) async throws {}
  }

  private actor DownloadCounter {
    private(set) var count = 0
    func record() { count += 1 }
  }

  private func makeAsset(bytesProvider: @escaping AssetRef.BytesProvider) -> (AssetRef, String) {
    let stableID = "fs:/library/fetch-\(UUID().uuidString).dng"
    let asset = AssetRef(
      displayName: "fetch.dng", hintExtension: "dng", stableID: stableID,
      bytesProvider: bytesProvider)
    return (asset, stableID)
  }

  func testNetworkFetchesRunWiderThanTheDecodeGate() async {
    let fetchCount = ThumbnailLoader.maxConcurrentDecodes + 2
    XCTAssertLessThanOrEqual(fetchCount, ThumbnailLoader.maxConcurrentSourceFetches)
    let source = HeldSource(waitsOnNetwork: true)
    let loader = ThumbnailLoader()
    let assets = (0..<fetchCount).map { _ in
      makeAsset(bytesProvider: { throw URLError(.notConnectedToInternet) })
    }
    defer { for (_, key) in assets { removeSourcelessThumbCacheFile(forKey: key) } }

    let cells = assets.map { asset in Task { await loader.load(for: asset.0, from: source) } }
    let deadline = ContinuousClock.now + .seconds(5)
    var started = 0
    while ContinuousClock.now < deadline {
      started = await source.probe.started
      if started == fetchCount { break }
      try? await Task.sleep(for: .milliseconds(5))
    }
    XCTAssertEqual(started, fetchCount, "every fetch is on the wire at once")

    await source.probe.releaseAll()
    for cell in cells { _ = await cell.value }
  }

  func testDecodeBoundSourcesStayOnTheDecodeGate() async {
    let fetchCount = ThumbnailLoader.maxConcurrentDecodes + 2
    let source = HeldSource(waitsOnNetwork: false)
    let loader = ThumbnailLoader()
    let assets = (0..<fetchCount).map { _ in
      makeAsset(bytesProvider: { throw URLError(.notConnectedToInternet) })
    }
    defer { for (_, key) in assets { removeSourcelessThumbCacheFile(forKey: key) } }

    let cells = assets.map { asset in Task { await loader.load(for: asset.0, from: source) } }
    let deadline = ContinuousClock.now + .seconds(5)
    while ContinuousClock.now < deadline {
      if await source.probe.started == ThumbnailLoader.maxConcurrentDecodes { break }
      try? await Task.sleep(for: .milliseconds(5))
    }
    try? await Task.sleep(for: .milliseconds(100))
    let started = await source.probe.started
    XCTAssertEqual(
      started, ThumbnailLoader.maxConcurrentDecodes, "Photos and SMB keep the decode cap")

    while await source.probe.started < fetchCount {
      await source.probe.releaseAll()
      try? await Task.sleep(for: .milliseconds(5))
    }
    await source.probe.releaseAll()
    for cell in cells { _ = await cell.value }
  }

  func testFallbackForAScrolledAwayCellNeverReadsTheOriginal() async throws {
    let downloads = DownloadCounter()
    let (asset, stableID) = makeAsset(bytesProvider: {
      await downloads.record()
      throw URLError(.timedOut)
    })
    defer { removeSourcelessThumbCacheFile(forKey: stableID) }
    let source = EmptySource()
    let loader = ThumbnailLoader()
    for _ in 0..<ThumbnailLoader.maxConcurrentDecodes { try await loader.originalSlots.acquire() }

    let cell = Task { await loader.load(for: asset, from: source) }
    let deadline = ContinuousClock.now + .seconds(5)
    while await source.thumbRequests == 0, ContinuousClock.now < deadline {
      try? await Task.sleep(for: .milliseconds(5))
    }
    try? await Task.sleep(for: .milliseconds(50))
    cell.cancel()
    try? await Task.sleep(for: .milliseconds(50))
    for _ in 0..<ThumbnailLoader.maxConcurrentDecodes { await loader.originalSlots.release() }
    _ = await cell.value

    let count = await downloads.count
    XCTAssertEqual(
      count, 0,
      "a cell that scrolled away while every place for originals was taken gets no RAW download")
  }

  func testAnUnreachableSourceDoesNotReadTheOriginal() async {
    let downloads = DownloadCounter()
    let (asset, stableID) = makeAsset(bytesProvider: {
      await downloads.record()
      throw URLError(.timedOut)
    })
    defer { removeSourcelessThumbCacheFile(forKey: stableID) }

    let result = await ThumbnailLoader().load(
      for: asset, from: FailingSource(failure: URLError(.timedOut)))

    XCTAssertNil(result)
    let count = await downloads.count
    XCTAssertEqual(count, 0, "a timed-out thumbnail must not fall back to the full original")
  }

  func testASourceWithNoThumbnailStillFallsBackToTheOriginal() async {
    let downloads = DownloadCounter()
    let (asset, stableID) = makeAsset(bytesProvider: {
      await downloads.record()
      throw URLError(.timedOut)
    })
    defer { removeSourcelessThumbCacheFile(forKey: stableID) }

    _ = await ThumbnailLoader().load(for: asset, from: EmptySource())

    let count = await downloads.count
    XCTAssertEqual(
      count, 1, "a source that answered it has no thumbnail still gets the local fallback")
  }

  /// A server that has no thumbnails sends each tile to the original, which
  /// can take minutes; photos on this device must not wait for that.
  func testOriginalsThatNeverArriveGiveTheirPlacesToOtherPhotos() async throws {
    let loader = ThumbnailLoader(files: .system, slotLimit: .milliseconds(100))
    let downloads = DownloadCounter()
    let stuck = (0..<ThumbnailLoader.maxConcurrentDecodes).map { _ in
      makeAsset(bytesProvider: {
        await downloads.record()
        try await Task.sleep(for: .seconds(60))
        throw URLError(.timedOut)
      }).0
    }
    let loads = stuck.map { asset in Task { await loader.load(for: asset, from: EmptySource()) } }
    defer { for load in loads { load.cancel() } }
    while await downloads.count < stuck.count { try await Task.sleep(for: .milliseconds(5)) }

    let other = expectation(description: "another photo gets a place")
    let waiting = Task {
      try await loader.acquireDecodeSlot()
      other.fulfill()
      await loader.releaseDecodeSlot()
    }
    await fulfillment(of: [other], timeout: 3)
    waiting.cancel()
  }

  func testTransientClassification() {
    XCTAssertTrue(ThumbnailLoader.isTransientSourceFailure(URLError(.networkConnectionLost)))
    XCTAssertTrue(ThumbnailLoader.isTransientSourceFailure(CancellationError()))
    XCTAssertFalse(ThumbnailLoader.isTransientSourceFailure(NSError(domain: "Other", code: 503)))
  }
}
