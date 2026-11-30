import XCTest

@testable import MapleCore
@testable import MapleLibrary
@testable import MapleRender

final class PreviewRefinementBackoffTests: XCTestCase {
  private let transient = PreviewFetchOutcome.transientFailure(reason: "read timed out")

  func test_transientFailuresBackOff2_4_8_16ThenStayAt16() {
    var backoff = PreviewRefinementBackoff()
    let delays = (0..<7).map { _ in backoff.delay(after: transient) }
    XCTAssertEqual(delays, [2, 4, 8, 16, 16, 16, 16])
  }

  func test_notFoundAndDataStopRetrying() {
    var backoff = PreviewRefinementBackoff()
    XCTAssertNil(backoff.delay(after: .notFound(reason: "missing")))
    XCTAssertNil(backoff.delay(after: .data(Data([1]))))
    XCTAssertEqual(backoff.failures, 0, "a terminal outcome does not advance the schedule")
  }

  func test_resetRestartsTheSchedule() {
    var backoff = PreviewRefinementBackoff()
    _ = backoff.delay(after: transient)
    _ = backoff.delay(after: transient)
    backoff.reset()
    XCTAssertEqual(backoff.delay(after: transient), 2)
  }

  // MARK: PreviewLoadLog

  func test_logLineCarriesEveryFieldAndHidesFolderNames() {
    let line = PreviewLoadLog.message(
      stage: .refine, event: .fail, assetID: "fs:/srv/photos/Private Trip/IMG_1.DNG",
      sourceKind: "smb", targetPx: 2048, bytes: nil, elapsedMs: 312,
      reason: "read timed out")
    XCTAssertTrue(line.hasPrefix("preview stage=refine event=fail asset=path#"))
    XCTAssertTrue(line.contains(".dng source=smb target_px=2048 elapsed_ms=312"))
    XCTAssertTrue(line.hasSuffix(#"reason="read timed out""#))
    XCTAssertFalse(line.contains("Private"))
    XCTAssertFalse(line.contains("bytes="))
  }

  func test_redactedIDIsStableAndOpaqueIDsPassThrough() {
    let id = "fs:/srv/photos/a.dng"
    XCTAssertEqual(PreviewLoadLog.redactedAssetID(id), PreviewLoadLog.redactedAssetID(id))
    XCTAssertNotEqual(
      PreviewLoadLog.redactedAssetID(id), PreviewLoadLog.redactedAssetID("fs:/srv/photos/b.dng"))
    XCTAssertEqual(PreviewLoadLog.redactedAssetID("a1b2c3"), "a1b2c3")
  }

  // MARK: ThumbnailSource.hasFixedPreviewTier

  func test_onlyPhotoKitRendersToTheRequestedSize() {
    XCTAssertFalse(ThumbnailSource.photoKit(localID: "x").hasFixedPreviewTier)
    let ref = AssetRef(url: URL(fileURLWithPath: "/tmp/a.dng"))
    XCTAssertTrue(ThumbnailSource.local(ref, source: nil).hasFixedPreviewTier)
  }
}
