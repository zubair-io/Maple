// PanoMemoryGateTests.swift — the merge session refuses a stitch the frames
// alone cannot fit, and stops a run when the system warns that memory is
// low (P1 of the panorama memory review).

import XCTest
@testable import MapleCore
@testable import MapleRender

@MainActor
final class PanoMemoryGateTests: XCTestCase {
    private let sizes = PanoStitchSizes(
        canvasWidth: 30_400, canvasHeight: 8_430, largestFramePixels: 48_771_072, frameCount: 40,
        scratchBytes: 24_000_000_000)
    private var assets: [AssetRef] { (0..<3).map { AssetRef.preview(displayName: "IMG_\($0).dng") } }

    private func session(
        available: Int?, holdPreviews: Bool = false, runsInDeviceMemory: Bool = true
    ) async -> (PanoMergeSession, RecordingStitcher) {
        let stitcher = RecordingStitcher()
        stitcher.runsInDeviceMemory = runsInDeviceMemory
        stitcher.previewSizes = sizes
        stitcher.holdPreviews = holdPreviews
        let session = PanoMergeSession(
            stitcher: stitcher, previewDebounce: .milliseconds(20), availableMemory: { available })
        session.preview(assets: assets)
        let deadline = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < deadline {
            if holdPreviews ? !stitcher.previewCalls.isEmpty : session.lastPreview != nil { break }
            try? await Task.sleep(for: .milliseconds(5))
        }
        return (session, stitcher)
    }

    private var headBytes: Int { PanoMemoryModel().headBytes(sizes) }

    func testFramesThatCannotFitAtAnySizeBlockCreatePanorama() async {
        let (session, stitcher) = await session(available: headBytes / 2)
        guard case .tooLarge = session.memoryFit else {
            return XCTFail("expected tooLarge, got \(String(describing: session.memoryFit))")
        }
        XCTAssertTrue(session.stitchBlockedByMemory)

        session.start(assets: assets)
        let deadline = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < deadline {
            if case .error = session.state { break }
            try? await Task.sleep(for: .milliseconds(5))
        }
        guard case .error(let error) = session.state else {
            return XCTFail("expected the start to be refused, got \(session.state)")
        }
        XCTAssertEqual(error.message, PanoStitcherError.insufficientMemory.errorDescription)
        try? await Task.sleep(for: .milliseconds(50))
        XCTAssertTrue(stitcher.stitchCaps.isEmpty, "no stitch may run")
    }

    func testFramesThatFitDoNotBlock() async {
        let (session, _) = await session(available: Int.max / 4)
        XCTAssertNotNil(session.memoryFit)
        XCTAssertFalse(session.stitchBlockedByMemory)
    }

    func testNoMemoryLimitNeverBlocks() async {
        let (session, _) = await session(available: nil)
        XCTAssertNil(session.memoryFit)
        XCTAssertFalse(session.stitchBlockedByMemory)
    }

    func testMemoryPressureStopsARunningPreviewWithAMessage() async {
        let (session, stitcher) = await session(available: Int.max / 4, holdPreviews: true)
        XCTAssertTrue(session.isPreviewing)
        session.handleMemoryPressure()
        guard case .failed(let error) = session.previewState else {
            return XCTFail("expected the preview to stop, got \(session.previewState)")
        }
        XCTAssertEqual(error.message, PanoStitcherError.stoppedForMemory.errorDescription)
        stitcher.holdPreviews = false
    }

    func testMemoryPressureIsIgnoredWhereTheOSSetsNoLimit() async {
        let (session, stitcher) = await session(available: nil, holdPreviews: true)
        session.handleMemoryPressure()
        XCTAssertTrue(session.isPreviewing)
        stitcher.holdPreviews = false
    }

    func testClosingTheMergeDiscardsThePreviewCache() async {
        let (session, stitcher) = await session(available: nil)
        session.cancel()
        XCTAssertEqual(stitcher.discardedPreviewCaches, 1)
    }

    func testAStitchThatRunsElsewhereIsNeverSizedOrRefusedByThisDevicesMemory() async {
        let (session, stitcher) = await session(available: headBytes / 2, runsInDeviceMemory: false)
        XCTAssertNil(session.memoryFit)
        XCTAssertFalse(session.stitchBlockedByMemory)

        session.start(assets: assets)
        let deadline = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < deadline, stitcher.stitchCaps.isEmpty {
            try? await Task.sleep(for: .milliseconds(5))
        }
        XCTAssertEqual(stitcher.stitchCaps, [nil], "it runs, with no canvas cap from this device")
    }

    func testMemoryPressureLeavesAStitchThatRunsElsewhereAlone() async {
        let (session, stitcher) = await session(
            available: Int.max / 4, holdPreviews: true, runsInDeviceMemory: false)
        session.handleMemoryPressure()
        XCTAssertTrue(session.isPreviewing)
        stitcher.holdPreviews = false
    }

    func testSwitchingStitcherStopsTheWorkDropsTheAlignmentAndPreviewsAgain() async {
        let (session, first) = await session(available: nil)
        XCTAssertNotNil(session.alignment)
        let second = RecordingStitcher()
        second.previewSizes = sizes

        session.use(second)
        XCTAssertTrue(session.stitcher === second)
        XCTAssertNil(session.alignment, "one stitcher cannot reuse another's alignment")
        XCTAssertEqual(first.discardedPreviewCaches, 1)
        let deadline = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < deadline, second.previewCalls.isEmpty {
            try? await Task.sleep(for: .milliseconds(5))
        }
        XCTAssertEqual(second.previewCalls.count, 1, "the same frames are previewed by the new one")
        XCTAssertNil(second.previewCalls.first?.alignment)

        let calls = first.previewCalls.count
        session.use(second)
        XCTAssertEqual(first.previewCalls.count, calls, "using the stitcher already in use does nothing")
    }

    func testAStitcherRunsOnThisDeviceAndAppliesEdgesUnlessItSaysOtherwise() {
        let stitcher = MockPanoStitcher()
        XCTAssertTrue(stitcher.runsInDeviceMemory)
        XCTAssertTrue(stitcher.supportsEdges)
        XCTAssertNil(PanoResult(outputURL: URL(fileURLWithPath: "/tmp/p.tif"), reportSummary: "").hostResult)
    }
}
