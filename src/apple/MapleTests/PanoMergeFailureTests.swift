import MapleCore
import SwiftUI
import XCTest

@testable import MapleLibraryUI

private final class FailingStitcher: PanoStitching {
  struct Failure: LocalizedError {
    var errorDescription: String? { "The frames do not overlap." }
  }

  func cancel() {}

  func stitch(
    assets: [AssetRef], options: PanoOptions, alignment: PanoAlignment?, maxCanvasPixels: Int?,
    progress: @escaping @MainActor (PanoStage, Double) -> Void
  ) async throws -> PanoResult { throw Failure() }

  func preview(
    assets: [AssetRef], options: PanoOptions, alignment: PanoAlignment?,
    progress: @escaping @MainActor (PanoStage, Double) -> Void
  ) async throws -> PanoPreview { throw Failure() }
}

/// #6914: the strip that stays in view above the options says that the full
/// stitch failed.
@MainActor
final class PanoMergeFailureTests: XCTestCase {
  func testTheStripThatStaysInViewReportsAFailedMerge() async throws {
    let session = PanoMergeSession(stitcher: FailingStitcher())
    let quiet = height(of: session)
    session.start(
      assets: (0..<2).map { AssetRef(url: URL(fileURLWithPath: "/tmp/pano-failure/\($0).dng")) })
    for _ in 0..<200 where session.isRunning { try await Task.sleep(for: .milliseconds(10)) }
    guard case .error(let error) = session.state else { return XCTFail("\(session.state)") }
    XCTAssertEqual(error.message, "The frames do not overlap.")
    XCTAssertGreaterThan(height(of: session), quiet + 40, "a title, the reason and Try Again")
  }

  private func height(of session: PanoMergeSession) -> CGFloat {
    let strip = PanoPreviewSection(session: session, onRetry: {}, onTryAgain: {})
      .frame(width: 390)
    return ImageRenderer(content: strip).cgImage.map { CGFloat($0.height) } ?? 0
  }
}
