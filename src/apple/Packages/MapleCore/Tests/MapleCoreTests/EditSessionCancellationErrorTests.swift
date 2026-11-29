// EditSessionCancellationErrorTests — a cancellation is never a save error
// (#5735). The editor showed "The operation couldn't be completed.
// (Swift.CancellationError error 1.)" in its red banner because cancelled
// work was stored as the session's sidecar error. Every case round-trips a
// real .xmp beside the committed synthetic DNG in a temp directory; the
// dropped-read cases cancel only the first reads before the real store.

import XCTest

@testable import MapleCore

@MainActor
final class EditSessionCancellationErrorTests: EditorTestCase {
  private static let syntheticDNG: URL = {
    var url = URL(fileURLWithPath: #filePath)
    for _ in 0..<5 { url.deleteLastPathComponent() }
    return url.appendingPathComponent("MapleUITests/Fixtures/synthetic/grey-l018-rggb.dng")
  }()

  private func makeRaw() throws -> URL {
    let dir = try SidecarContractIO.makeTempDirectory(prefix: "cancellation-error")
    addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
    let raw = dir.appendingPathComponent("grey.dng")
    try FileManager.default.copyItem(at: Self.syntheticDNG, to: raw)
    return raw
  }

  private func savedCulling(beside raw: URL) throws -> CullingState {
    try XMPParser.parse(data: Data(contentsOf: SidecarPath.sidecarURL(for: raw))).1
  }

  func testLeavingAnUnloadedEditorShowsNoSaveError() async throws {
    let session = EditSession(asset: AssetRef(url: try makeRaw()))

    await session.persistDisplayPreviewOnExit()

    XCTAssertNil(session.sidecarError)
    XCTAssertFalse(session.sidecarLoadFailed)
  }

  func testCancelledExitWithAQueuedRatingShowsNoSaveError() async throws {
    let raw = try makeRaw()
    let session = EditSession(asset: AssetRef(url: raw))
    session.culling.stars = 3

    let exit = Task { await session.persistDisplayPreviewOnExit() }
    exit.cancel()
    await exit.value

    XCTAssertNil(session.sidecarError, "a cancelled exit is not a failed save")
    XCTAssertFalse(session.sidecarLoadFailed)

    try await session.flushPendingSidecarWriteConfirmed()
    XCTAssertEqual(try savedCulling(beside: raw).stars, 3, "the queued rating still lands")
  }

  func testCancelledConfirmedFlushReportsCancellationNotASaveError() async throws {
    let session = EditSession(asset: AssetRef(url: try makeRaw()))
    session.culling.stars = 2

    let flush = Task { try await session.flushPendingSidecarWriteConfirmed() }
    flush.cancel()
    do {
      try await flush.value
      XCTFail("a cancelled flush with an unmerged rating must not report success")
    } catch {
      XCTAssertTrue(error is CancellationError)
    }
    XCTAssertNil(session.sidecarError)
  }

  private func sessionDroppingReads(_ cancelledReads: Int) throws -> EditSession {
    let raw = try makeRaw()
    let store = CancelledReadsStore(
      cancelledReads: cancelledReads, backing: XMPSidecarStore(rawURL: raw))
    let asset = AssetRef(
      displayName: "IMG_5735", hintExtension: "dng", stableID: "smb:a-5735",
      bytesProvider: { throw URLError(.notConnectedToInternet) })
    return EditSession(asset: asset, remoteSidecarStore: store)
  }

  func testSidecarReadCancelledElsewhereStillHydrates() async throws {
    let session = try sessionDroppingReads(1)

    await session.loadSidecar()

    XCTAssertTrue(session.hasLoadedSidecar, "one dropped read is retried, not treated as failed")
    XCTAssertFalse(session.sidecarLoadFailed)
    XCTAssertNil(session.sidecarError)
  }

  func testRepeatedlyCancelledSidecarReadPausesEditingWithRetry() async throws {
    let session = try sessionDroppingReads(2)

    await session.loadSidecar()

    XCTAssertFalse(session.hasLoadedSidecar)
    XCTAssertTrue(
      session.sidecarLoadFailed, "a read the editor did not cancel must offer the Retry notice")
    await session.loadSidecar()
    XCTAssertTrue(session.hasLoadedSidecar, "Retry hydrates once the connection recovers")
  }

  func testCancellationIsClassifiedAcrossItsForms() {
    XCTAssertTrue(CancellationError().isCancellation)
    XCTAssertTrue(URLError(.cancelled).isCancellation)
    XCTAssertTrue(NSError(domain: NSURLErrorDomain, code: NSURLErrorCancelled).isCancellation)
    XCTAssertFalse(URLError(.timedOut).isCancellation)
    XCTAssertFalse(XMPStoreError.externalConflict(URL(fileURLWithPath: "/x.xmp")).isCancellation)
  }
}

private actor CancelledReadsStore: SidecarStoreProtocol {
  private var cancelledReads: Int
  private let backing: XMPSidecarStore

  init(cancelledReads: Int, backing: XMPSidecarStore) {
    self.cancelledReads = cancelledReads
    self.backing = backing
  }

  private func dropReadIfScheduled() throws {
    guard cancelledReads > 0 else { return }
    cancelledReads -= 1
    throw URLError(.cancelled)
  }

  func load() async throws -> (AdjustmentModel, CullingState) {
    try dropReadIfScheduled()
    return try await backing.load()
  }

  func loadIfPresent() async throws -> (AdjustmentModel, CullingState)? {
    try dropReadIfScheduled()
    return try await backing.loadIfPresent()
  }

  func update(model: AdjustmentModel, culling: CullingState) async {
    await backing.update(model: model, culling: culling)
  }

  func flush() async { await backing.flush() }

  func writeConfirmed(model: AdjustmentModel, culling: CullingState) async throws {
    try await backing.writeConfirmed(model: model, culling: culling)
  }

  func errors() async -> AsyncStream<Error> { await backing.errors() }
}
