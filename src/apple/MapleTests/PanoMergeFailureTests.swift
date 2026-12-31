import MapleCore
import SwiftUI
import XCTest

@testable import MapleLibraryUI

private final class EndingStitcher: PanoStitching {
  struct Failure: LocalizedError {
    var errorDescription: String? { "The frames do not overlap." }
  }

  let output: URL?
  init(output: URL? = nil) { self.output = output }

  func cancel() {}

  func stitch(
    assets: [AssetRef], options: PanoOptions, alignment: PanoAlignment?, maxCanvasPixels: Int?,
    progress: @escaping @MainActor (PanoStage, Double) -> Void
  ) async throws -> PanoResult {
    guard let output else { throw Failure() }
    return PanoResult(outputURL: output, reportSummary: "Stitched 2 frames.")
  }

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
    let session = PanoMergeSession(stitcher: EndingStitcher())
    let quiet = height(of: session)
    session.start(
      assets: (0..<2).map { AssetRef(url: URL(fileURLWithPath: "/tmp/pano-failure/\($0).dng")) })
    for _ in 0..<200 where session.isRunning { try await Task.sleep(for: .milliseconds(10)) }
    guard case .error(let error) = session.state else { return XCTFail("\(session.state)") }
    XCTAssertEqual(error.message, "The frames do not overlap.")
    XCTAssertGreaterThan(height(of: session), quiet + 40, "a title, the reason and Try Again")
  }

  func testTheStripThatStaysInViewReportsAFinishedPanorama() async throws {
    let output = URL(fileURLWithPath: "/photos/City/Panoramas/city-pano.png")
    let session = PanoMergeSession(stitcher: EndingStitcher(output: output))
    let quiet = height(of: session)
    session.start(
      assets: (0..<2).map { AssetRef(url: URL(fileURLWithPath: "/tmp/pano-done/\($0).dng")) })
    for _ in 0..<200 where session.isRunning { try await Task.sleep(for: .milliseconds(10)) }
    guard case .done(let result) = session.state else { return XCTFail("\(session.state)") }
    XCTAssertGreaterThan(height(of: session), quiet + 40, "a title and where it was saved")
    XCTAssertEqual(
      PanoPreviewSection.savedLine(result.outputURL),
      "Saved in the Panoramas folder as city-pano.png")
  }

  private func height(of session: PanoMergeSession) -> CGFloat {
    let strip = PanoPreviewSection(session: session, onRetry: {}, onTryAgain: {})
      .frame(width: 390)
    return ImageRenderer(content: strip).cgImage.map { CGFloat($0.height) } ?? 0
  }
}
