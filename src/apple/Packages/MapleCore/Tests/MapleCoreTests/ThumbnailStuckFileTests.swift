// ThumbnailStuckFileTests.swift — a file whose bytes never arrive (a cloud
// file still to download, a share that went away) must not stop the
// thumbnails of any other photo.
//
// A named pipe nobody writes to stands in for such a file: opening it blocks
// for as long as the test keeps it. The checks wait on XCTest expectations,
// not `await`, so they still report when Swift's shared threads are all held.

import CoreGraphics
import ImageIO
import UniformTypeIdentifiers
import XCTest
import os

@testable import MapleFormats
@testable import MapleRender

final class ThumbnailStuckFileTests: XCTestCase {
  private var folder: URL!
  private var pipes: [URL] = []

  override func setUpWithError() throws {
    folder = FileManager.default.temporaryDirectory
      .appendingPathComponent("stuck-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  }

  override func tearDown() {
    releasePipes()
    try? FileManager.default.removeItem(at: folder)
  }

  func testStuckOriginalsLeaveOtherFetchesRunning() throws {
    let loader = ThumbnailLoader()
    let stuck = try openStuckPhotos(2 * ProcessInfo.processInfo.activeProcessorCount, with: loader)
    defer { for task in stuck { task.cancel() } }

    let gate = ThumbnailFetchGate(maxConcurrent: 4)
    let answered = expectation(description: "a photo library fetch answers")
    Task.detached {
      if await gate.fetch(key: "photo", { Data([1]) }) != nil { answered.fulfill() }
    }
    wait(for: [answered], timeout: 5)
  }

  /// As many stuck photos as the loader has places, and one that is fine.
  func testStuckOriginalsLeaveOtherPhotosLoading() throws {
    let loader = ThumbnailLoader(files: .system, slotLimit: .seconds(1))
    let stuck = try openStuckPhotos(ThumbnailLoader.maxConcurrentDecodes + 2, with: loader)
    defer { for task in stuck { task.cancel() } }

    let elsewhere = folder.appendingPathComponent("elsewhere")
    try FileManager.default.createDirectory(at: elsewhere, withIntermediateDirectories: true)
    let photo = elsewhere.appendingPathComponent("fine.jpg")
    try writeJPEG(to: photo)
    let loaded = expectation(description: "a photo in another folder loads")
    Task.detached {
      if await loader.load(for: photo) != nil { loaded.fulfill() }
    }
    wait(for: [loaded], timeout: 10)
  }

  /// Opening another folder forgets the first one's loads, not the places
  /// they still hold.
  func testLeavingAStuckFolderStillGivesItsPlacesBack() throws {
    let loader = ThumbnailLoader(files: .system, slotLimit: .seconds(3))
    let stuck = try openStuckPhotos(ThumbnailLoader.maxConcurrentDecodes + 2, with: loader)
    defer { for task in stuck { task.cancel() } }
    let elsewhere = folder.appendingPathComponent("elsewhere")
    try FileManager.default.createDirectory(at: elsewhere, withIntermediateDirectories: true)
    let photo = elsewhere.appendingPathComponent("fine.jpg")
    try writeJPEG(to: photo)
    let loaded = expectation(description: "a photo in the new folder loads")
    Task.detached {
      await loader.cancelAll()
      if await loader.load(for: photo) != nil { loaded.fulfill() }
    }
    wait(for: [loaded], timeout: 12)
  }

  /// Each grid tile looks its file up before it loads.
  func testStuckLookupsLeaveOtherTilesLookingUp() throws {
    let release = DispatchSemaphore(value: 0)
    let count = DevelopedImageRevision.sourceStampLookupWidth + 1
    defer { for _ in 0..<count { release.signal() } }
    let tile = ThumbnailSource.local(
      AssetRef(url: folder.appendingPathComponent("tile.dng")), source: nil)
    for _ in 0..<count {
      Task { @MainActor in
        _ = await DevelopedImageRevision.shared.decodedKeyAsync(for: "stuck", source: tile) { _ in
          await withCheckedContinuation { done in
            DispatchQueue.global().async {
              release.wait()
              done.resume()
            }
          }
          return nil
        }
      }
    }
    Thread.sleep(forTimeInterval: 0.5)
    let found = expectation(description: "another tile finds its file")
    Task { @MainActor in
      let key = await DevelopedImageRevision.shared.decodedKeyAsync(for: "fine", source: tile) {
        _ in "stamp"
      }
      if key != "fine" { found.fulfill() }
    }
    wait(for: [found], timeout: 10)
  }

  /// Offline, with the photo here and its stored thumbnail not.
  func testAStoredThumbnailThatCannotArriveLeavesThePhotoItself() async throws {
    let url = folder.appendingPathComponent("here.jpg")
    try writeJPEG(to: url)
    for download in [
      { @Sendable (_: URL) async throws in throw CocoaError(.ubiquitousFileUnavailable) },
      { @Sendable (_: URL) async throws in try await Task.sleep(for: .seconds(60)) },
    ] {
      let loader = ThumbnailLoader(
        files: FileArrival(isHere: { $0 == url || $0.pathExtension == "xmp" }, download: download))
      let loaded = expectation(description: "the thumbnail comes from the photo")
      Task {
        if await loader.load(for: url) != nil { loaded.fulfill() }
      }
      await fulfillment(of: [loaded], timeout: 10)
      await ThumbnailDiskCache.shared.removeThumbnail(for: url)
    }
  }

  /// A photo still in the cloud holds no place while it downloads, and its
  /// thumbnail follows once it has arrived.
  func testAPhotoStillDownloadingHoldsNoPlaceAndLoadsOnceItArrives() async throws {
    let cloud = FakeCloud()
    let loader = ThumbnailLoader(files: cloud.arrival, slotLimit: .seconds(60))
    let waiting = try (0..<ThumbnailLoader.maxConcurrentDecodes + 4).map { index in
      let url = folder.appendingPathComponent("cloud-\(index).jpg")
      try writeJPEG(to: url)
      cloud.hold(url)
      return Task { await loader.load(for: url) }
    }
    while cloud.requested < waiting.count { try await Task.sleep(for: .milliseconds(10)) }

    let photo = folder.appendingPathComponent("here.jpg")
    try writeJPEG(to: photo)
    let here = await loader.load(for: photo)
    XCTAssertNotNil(here)

    cloud.releaseAll()
    for task in waiting {
      let data = await task.value
      XCTAssertNotNil(data)
    }
  }

  func testLeavingTheFolderEndsTheWaitForItsDownloads() async throws {
    let cloud = FakeCloud()
    let loader = ThumbnailLoader(files: cloud.arrival)
    let url = folder.appendingPathComponent("cloud.jpg")
    try writeJPEG(to: url)
    cloud.hold(url)
    let load = Task { await loader.load(for: url) }
    while cloud.requested < 1 { try await Task.sleep(for: .milliseconds(10)) }
    load.cancel()
    _ = await load.value
    while cloud.isWaiting { try await Task.sleep(for: .milliseconds(10)) }

    cloud.releaseAll()
    let again = await loader.load(for: url)
    XCTAssertNotNil(again, "coming back loads it")
  }

  /// A memory warning empties the caches, not the loads that are under way.
  func testAMemoryWarningLosesNoThumbnail() async throws {
    let cloud = FakeCloud()
    let loader = ThumbnailLoader(files: cloud.arrival)
    let urls = try (0..<24).map { index in
      let url = folder.appendingPathComponent("warned-\(index).jpg")
      try writeJPEG(to: url)
      if index.isMultiple(of: 2) { cloud.hold(url) }
      return url
    }
    let loads = urls.map { url in Task { await loader.load(for: url) } }
    while cloud.requested < urls.count / 2 { try await Task.sleep(for: .milliseconds(10)) }
    await loader.handleMemoryPressure()
    cloud.releaseAll()
    for load in loads {
      let data = await load.value
      XCTAssertNotNil(data)
    }

    await loader.handleMemoryPressure()
    for url in urls {
      let data = await loader.load(for: url)
      XCTAssertNotNil(data, "still there after another warning")
    }
  }

  /// The system's own wait, held up by another program writing the file.
  func testTheSystemWaitForAFileEndsWhenItIsFreeOrNobodyWantsIt() async throws {
    let url = folder.appendingPathComponent("busy.jpg")
    try writeJPEG(to: url)
    let isWriting = expectation(description: "the writer holds the file")
    let release = DispatchSemaphore(value: 0)
    DispatchQueue.global().async {
      NSFileCoordinator().coordinate(writingItemAt: url, error: nil) { _ in
        isWriting.fulfill()
        release.wait()
      }
    }
    await fulfillment(of: [isWriting], timeout: 5)
    let system = FileArrival(isHere: { _ in false }, download: FileArrival.system.download)
    let unwanted = Task { try await system.wait(for: [url]) }
    let wanted = Task { try await system.wait(for: [url]) }
    try await Task.sleep(for: .milliseconds(200))
    unwanted.cancel()
    let result = await unwanted.result
    XCTAssertThrowsError(try result.get())
    release.signal()
    try await wanted.value
  }

  func testAFolderThatStoppedAnsweringGetsNoFurtherThreads() async throws {
    let tracker = OverdueReads(limit: 1, patience: .milliseconds(50))
    let stuck = folder.appendingPathComponent("stuck.dng")
    let release = DispatchSemaphore(value: 0)
    let first = Task { try await FileReads.run(stuck, tracker: tracker) { release.wait() } }
    try await Task.sleep(for: .milliseconds(200))
    do {
      try await FileReads.run(stuck, tracker: tracker) {}
      XCTFail("the folder has a read that is overdue")
    } catch is FileReads.FolderNotAnswering {}
    let other = folder.appendingPathComponent("other/fine.dng")
    try await FileReads.run(other, tracker: tracker) {}
    release.signal()
    try await first.value
    try await FileReads.run(stuck, tracker: tracker) {}
  }

  func testAskingForOneStuckFileAgainLeavesItsFolderAnswering() async throws {
    let tracker = OverdueReads(limit: 2, patience: .milliseconds(50))
    let stuck = folder.appendingPathComponent("stuck.jpg")
    let release = DispatchSemaphore(value: 0)
    defer { for _ in 0..<3 { release.signal() } }
    for _ in 0..<3 {
      Task { try await FileReads.run(stuck, tracker: tracker) { release.wait() } }
      try await Task.sleep(for: .milliseconds(150))
    }
    let fine = folder.appendingPathComponent("fine.jpg")
    try await FileReads.run(fine, tracker: tracker) {}
  }

  /// Dispatch has a limited number of threads for the whole app, too.
  func testAFolderHasOnlySoManyReadsAtOnce() async throws {
    let tracker = OverdueReads(limit: 100, patience: .seconds(30), width: 4)
    let running = OSAllocatedUnfairLock(initialState: (now: 0, most: 0))
    try await withThrowingTaskGroup(of: Void.self) { group in
      for index in 0..<40 {
        let url = folder.appendingPathComponent("\(index).jpg")
        group.addTask {
          try await FileReads.run(url, tracker: tracker) {
            running.withLock { $0 = ($0.now + 1, max($0.most, $0.now + 1)) }
            Thread.sleep(forTimeInterval: 0.01)
            running.withLock { $0.now -= 1 }
          }
        }
      }
      try await group.waitForAll()
    }
    XCTAssertEqual(running.withLock { $0.most }, 4)
  }

  /// A film or sound file in the cloud can be gigabytes, and has no thumbnail.
  func testAFileThatHasNoThumbnailIsNotDownloaded() async throws {
    let url = folder.appendingPathComponent("memo.WAV")
    try Data([1]).write(to: url)
    let cloud = FakeCloud()
    cloud.hold(url)
    defer { cloud.releaseAll() }
    let loader = ThumbnailLoader(files: cloud.arrival)
    let load = Task { await loader.load(for: url) }
    try await Task.sleep(for: .milliseconds(500))
    XCTAssertEqual(cloud.requested, 0)
    load.cancel()
  }

  private func writeJPEG(to url: URL) throws {
    let context = CGContext(
      data: nil, width: 64, height: 48, bitsPerComponent: 8, bytesPerRow: 0,
      space: CGColorSpace(name: CGColorSpace.sRGB)!,
      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    context.setFillColor(CGColor(red: 0.2, green: 0.5, blue: 0.8, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: 64, height: 48))
    let out = try XCTUnwrap(
      CGImageDestinationCreateWithURL(url as CFURL, UTType.jpeg.identifier as CFString, 1, nil))
    CGImageDestinationAddImage(out, context.makeImage()!, nil)
    XCTAssertTrue(CGImageDestinationFinalize(out))
  }

  /// Asks for `count` originals that never answer, as a grid does, and gives
  /// them time to block.
  private func openStuckPhotos(_ count: Int, with loader: ThumbnailLoader) throws
    -> [Task<Void, Never>]
  {
    let tasks = try (0..<count).map { index in
      let url = folder.appendingPathComponent("stuck-\(index).dng")
      guard mkfifo(url.path, 0o600) == 0 else { throw CocoaError(.fileWriteUnknown) }
      pipes.append(url)
      return Task.detached {
        async let seed = loader.loadCameraPreview(for: AssetRef(url: url))
        async let thumbnail = loader.load(for: url)
        _ = await (seed, thumbnail)
      }
    }
    Thread.sleep(forTimeInterval: 1)
    return tasks
  }

  /// Opening each pipe for writing lets its reader through, to an empty file.
  private func releasePipes() {
    let deadline = Date().addingTimeInterval(5)
    while Date() < deadline {
      let opened = pipes.map { open($0.path, O_WRONLY | O_NONBLOCK) }.filter { $0 >= 0 }
      for pipe in opened { close(pipe) }
      if opened.isEmpty { Thread.sleep(forTimeInterval: 0.2) }
      let again = pipes.map { open($0.path, O_WRONLY | O_NONBLOCK) }.filter { $0 >= 0 }
      for pipe in again { close(pipe) }
      if opened.isEmpty && again.isEmpty { return }
    }
  }
}

/// Files that are listed but whose bytes are held back until released.
private final class FakeCloud: Sendable {
  private struct State {
    var held: Set<URL> = []
    var requested = 0
    var waiting = 0
  }
  private let state = OSAllocatedUnfairLock(initialState: State())

  var arrival: FileArrival {
    FileArrival(
      isHere: { url in !self.state.withLock { $0.held.contains(url) } },
      download: { url in
        self.state.withLock {
          $0.requested += 1
          $0.waiting += 1
        }
        defer { self.state.withLock { $0.waiting -= 1 } }
        while self.state.withLock({ $0.held.contains(url) }) {
          try await Task.sleep(for: .milliseconds(5))
        }
      })
  }
  var requested: Int { state.withLock { $0.requested } }
  var isWaiting: Bool { state.withLock { $0.waiting > 0 } }
  func hold(_ url: URL) { state.withLock { _ = $0.held.insert(url) } }
  func releaseAll() { state.withLock { $0.held = [] } }
}
