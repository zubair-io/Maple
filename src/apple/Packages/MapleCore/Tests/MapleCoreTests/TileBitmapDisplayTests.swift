import CoreGraphics
import XCTest

@testable import MapleCore

@MainActor
final class TileBitmapDisplayTests: XCTestCase {
  private func makeImage() throws -> CGImage {
    let context = try XCTUnwrap(
      CGContext(
        data: nil, width: 2, height: 2, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
    return try XCTUnwrap(context.makeImage())
  }

  /// A tile showing `image` at revision `key`, verified for `reloadKey`.
  private func shownTile(
    _ image: CGImage, key: String, reloadKey: String, isLocal: Bool = true
  ) async -> TileBitmapDisplay {
    let tile = TileBitmapDisplay()
    let outcome = await tile.reload(
      reloadKey: reloadKey, isLocalSource: isLocal, resolveKey: { key }, onResolved: { _ in },
      cachedImage: { _ in nil }, load: { _, _ in image })
    XCTAssertEqual(outcome, .loaded)
    return tile
  }

  func testLocalTileNeverDrawsTheOldEditAtAnyStepOfAReload() async throws {
    let old = try makeImage()
    let camera = try makeImage()
    let final = try makeImage()
    let tile = await shownTile(old, key: "rev-1", reloadKey: "r1")
    XCTAssertTrue(tile.visibleImage(reloadKey: "r1", isLocalSource: true) === old)
    XCTAssertNil(
      tile.visibleImage(reloadKey: "r2", isLocalSource: true),
      "the frame before the reload task runs")

    var seen: [CGImage?] = []
    let outcome = await tile.reload(
      reloadKey: "r2", isLocalSource: true,
      resolveKey: {
        seen.append(tile.visibleImage(reloadKey: "r2", isLocalSource: true))
        return "rev-2"
      },
      onResolved: { _ in },
      cachedImage: { $0 == "camera:rev-2" ? camera : nil },
      load: { _, _ in
        seen.append(tile.visibleImage(reloadKey: "r2", isLocalSource: true))
        return final
      })

    XCTAssertEqual(outcome, .loaded)
    XCTAssertEqual(seen.count, 2)
    XCTAssertNil(seen[0], "while the key resolves")
    XCTAssertTrue(seen[1] === camera, "only this revision's camera pixels while loading")
    XCTAssertTrue(tile.visibleImage(reloadKey: "r2", isLocalSource: true) === final)
  }

  func testReloadCancelledWhileTheKeyResolvesKeepsTheBitmapForTheNextReload() async throws {
    let bitmap = try makeImage()
    let tile = await shownTile(bitmap, key: "rev-1", reloadKey: "r1")
    let gate = AsyncGate()

    let cancelled = Task { @MainActor in
      await tile.reload(
        reloadKey: "r1", isLocalSource: true,
        resolveKey: {
          await gate.wait()
          return "rev-1"
        },
        onResolved: { _ in XCTFail("a cancelled reload must not resolve") },
        cachedImage: { _ in nil }, load: { _, _ in nil })
    }
    await Task.yield()
    XCTAssertNil(tile.visibleImage(reloadKey: "r1", isLocalSource: true), "not re-verified yet")
    cancelled.cancel()
    await gate.open()
    let outcome = await cancelled.value
    XCTAssertEqual(outcome, .cancelled)
    XCTAssertNil(tile.visibleImage(reloadKey: "r1", isLocalSource: true))

    var loads = 0
    let next = await tile.reload(
      reloadKey: "r1", isLocalSource: true, resolveKey: { "rev-1" }, onResolved: { _ in },
      cachedImage: { _ in nil },
      load: { _, _ in
        loads += 1
        return nil
      })
    XCTAssertEqual(next, .reused)
    XCTAssertEqual(loads, 0, "the bitmap survived the cancelled reload: no decode")
    XCTAssertTrue(tile.visibleImage(reloadKey: "r1", isLocalSource: true) === bitmap)
  }

  func testReloadCancelledWhileLoadingNeverPublishesTheLateBitmap() async throws {
    let old = try makeImage()
    let late = try makeImage()
    let lateCamera = try makeImage()
    let tile = await shownTile(old, key: "rev-1", reloadKey: "r1")
    let entered = AsyncGate()
    let gate = AsyncGate()

    let cancelled = Task { @MainActor in
      await tile.reload(
        reloadKey: "r2", isLocalSource: true, resolveKey: { "rev-2" }, onResolved: { _ in },
        cachedImage: { _ in nil },
        load: { _, showCamera in
          await entered.open()
          await gate.wait()
          showCamera(lateCamera)
          return late
        })
    }
    await entered.wait()
    cancelled.cancel()
    await gate.open()
    let outcome = await cancelled.value

    XCTAssertEqual(outcome, .cancelled)
    let visible = tile.visibleImage(reloadKey: "r2", isLocalSource: true)
    XCTAssertFalse(visible === late)
    XCTAssertFalse(visible === lateCamera, "camera pixels from a cancelled reload")
    XCTAssertFalse(visible === old)
  }

  func testCameraPixelsReportedDuringALoadAreDrawnForThatReload() async throws {
    let old = try makeImage()
    let camera = try makeImage()
    let final = try makeImage()
    let tile = await shownTile(old, key: "rev-1", reloadKey: "r1")
    var duringLoad: CGImage?

    let outcome = await tile.reload(
      reloadKey: "r2", isLocalSource: true, resolveKey: { "rev-2" }, onResolved: { _ in },
      cachedImage: { _ in nil },
      load: { _, showCamera in
        showCamera(camera)
        duringLoad = tile.visibleImage(reloadKey: "r2", isLocalSource: true)
        return final
      })

    XCTAssertEqual(outcome, .loaded)
    XCTAssertTrue(duringLoad === camera)
    XCTAssertNil(tile.visibleImage(reloadKey: "r1", isLocalSource: true))
    XCTAssertTrue(tile.visibleImage(reloadKey: "r2", isLocalSource: true) === final)
  }

  func testTileThatDisappearedDrawsNothingUntilItIsReVerifiedAfterASidecarChange() async throws {
    let old = try makeImage()
    let newer = try makeImage()
    let tile = await shownTile(old, key: "rev-1", reloadKey: "r1")

    tile.disappear()
    XCTAssertNil(
      tile.visibleImage(reloadKey: "r1", isLocalSource: true),
      "re-shown with an unchanged reload key but a replaced sidecar")

    var seen: [CGImage?] = []
    let outcome = await tile.reload(
      reloadKey: "r1", isLocalSource: true,
      resolveKey: {
        seen.append(tile.visibleImage(reloadKey: "r1", isLocalSource: true))
        return "rev-2"
      },
      onResolved: { _ in }, cachedImage: { _ in nil },
      load: { _, _ in
        seen.append(tile.visibleImage(reloadKey: "r1", isLocalSource: true))
        return newer
      })

    XCTAssertEqual(outcome, .loaded)
    XCTAssertTrue(seen.allSatisfy { $0 == nil })
    XCTAssertTrue(tile.visibleImage(reloadKey: "r1", isLocalSource: true) === newer)
  }

  func testTileThatDisappearedAndComesBackUnchangedReusesItsBitmapWithoutADecode() async throws {
    let bitmap = try makeImage()
    let tile = await shownTile(bitmap, key: "rev-1", reloadKey: "r1")
    tile.disappear()

    var loads = 0
    let outcome = await tile.reload(
      reloadKey: "r1", isLocalSource: true, resolveKey: { "rev-1" }, onResolved: { _ in },
      cachedImage: { _ in nil },
      load: { _, _ in
        loads += 1
        return nil
      })

    XCTAssertEqual(outcome, .reused)
    XCTAssertEqual(loads, 0)
    XCTAssertTrue(tile.visibleImage(reloadKey: "r1", isLocalSource: true) === bitmap)
  }

  func testLocalTileAdoptsAnAlreadyDecodedNewRevisionAndNeverTheOldOne() async throws {
    let old = try makeImage()
    let newer = try makeImage()
    let tile = await shownTile(old, key: "rev-1", reloadKey: "r1")
    let outcome = await tile.reload(
      reloadKey: "r2", isLocalSource: true, resolveKey: { "rev-2" }, onResolved: { _ in },
      cachedImage: { $0 == "rev-2" ? newer : nil }, load: { _, _ in nil })
    XCTAssertEqual(outcome, .adopted)
    XCTAssertTrue(tile.visibleImage(reloadKey: "r2", isLocalSource: true) === newer)
  }

  func testNonLocalTileKeepsItsBitmapWhileItsKeyResolves() async throws {
    let bitmap = try makeImage()
    let tile = await shownTile(bitmap, key: "rev-1", reloadKey: "r1", isLocal: false)
    var seen: CGImage?
    let outcome = await tile.reload(
      reloadKey: "r1", isLocalSource: false,
      resolveKey: {
        seen = tile.visibleImage(reloadKey: "r1", isLocalSource: false)
        return "rev-1"
      },
      onResolved: { _ in }, cachedImage: { _ in nil }, load: { _, _ in nil })
    XCTAssertEqual(outcome, .reused)
    XCTAssertTrue(seen === bitmap)
  }
}

private actor AsyncGate {
  private var continuation: CheckedContinuation<Void, Never>?
  private var isOpen = false

  func wait() async {
    guard !isOpen else { return }
    await withCheckedContinuation { continuation = $0 }
  }

  func open() {
    isOpen = true
    continuation?.resume()
    continuation = nil
  }
}
