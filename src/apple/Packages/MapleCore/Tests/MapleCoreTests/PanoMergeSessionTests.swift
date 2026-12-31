// PanoMergeSessionTests.swift
// Unit tests for PanoMergeSession state transitions.
//
// Uses a SynchronousMockStitcher (instant, no async delays) so the tests
// run without real-time waits.
//
// Ticket: #1236 / Part of #1234

import Testing
import Foundation
@testable import MapleCore

// MARK: - SynchronousMockStitcher

/// Instant stitcher for testing — walks all stages with zero delay and
/// returns a fake result. Respects cancellation.
private final class SynchronousMockStitcher: PanoStitching {
    // nonisolated(unsafe) avoids the Swift 6 Sendable mutation warning on
    // this test-only class while keeping the package on Swift 5 language mode.
    nonisolated(unsafe) var shouldFail: Bool = false
    nonisolated(unsafe) var matcher: PanoMatcherOutcome = .used(.classical)
    nonisolated(unsafe) var needsFramesOnDevice = true
    nonisolated(unsafe) private var cancelledFlag: Bool = false

    func cancel() { cancelledFlag = true }

    func stitch(
        assets: [AssetRef],
        options: PanoOptions,
        alignment: PanoAlignment?,
        maxCanvasPixels: Int?,
        progress: @escaping @MainActor (PanoStage, Double) -> Void
    ) async throws -> PanoResult {
        cancelledFlag = false
        if shouldFail { throw TestStitcherError.deliberate }

        for stage in PanoStage.allCases {
            guard !cancelledFlag else { throw CancellationError() }
            await MainActor.run { progress(stage, 1.0) }
        }

        let dir = FileManager.default.temporaryDirectory
        let url = dir.appendingPathComponent("test-pano-\(UUID().uuidString).tiff")
        // Write a trivially small file so outputURL is non-nil on disk.
        try Data("mock".utf8).write(to: url)
        return PanoResult(outputURL: url, reportSummary: "test summary", matcher: matcher)
    }
    func preview(
        assets: [AssetRef],
        options: PanoOptions,
        alignment: PanoAlignment?,
        progress: @escaping @MainActor (PanoStage, Double) -> Void
    ) async throws -> PanoPreview {
        throw TestStitcherError.deliberate
    }
}

private enum TestStitcherError: Error { case deliberate }

// MARK: - PanoMergeSessionTests

@MainActor
struct PanoMergeSessionTests {
    @Test("frames that are not RAW are reported, and start no preview")
    func framesNotRaw() {
        let raw = AssetRef(url: URL(fileURLWithPath: "/tmp/IMG_0.dng"))
        let jpeg = AssetRef(url: URL(fileURLWithPath: "/tmp/IMG_1.jpg"))
        let session = PanoMergeSession(stitcher: SynchronousMockStitcher())
        #expect(!session.framesNotRaw([raw, raw]))
        #expect(session.framesNotRaw([raw, jpeg]))

        session.preview(assets: [raw, jpeg])
        #expect(!session.isPreviewing)
        session.options.strategy = .tile
        #expect(!session.isPreviewing)
    }

    @Test("frames with no file here block Create Panorama only for a stitcher that reads files here")
    func framesMissingOnDevice() {
        let onDisk = (0..<2).map { AssetRef(url: URL(fileURLWithPath: "/tmp/IMG_\($0).dng")) }
        let withoutFiles = (0..<2).map { AssetRef.preview(displayName: "IMG_\($0).dng") }
        let device = SynchronousMockStitcher()
        let session = PanoMergeSession(stitcher: device)
        #expect(!session.framesMissingOnDevice(onDisk))
        #expect(session.framesMissingOnDevice(withoutFiles))

        let remote = SynchronousMockStitcher()
        remote.needsFramesOnDevice = false
        session.use(remote)
        #expect(!session.framesMissingOnDevice(withoutFiles))
    }


    private func makeAssets(_ count: Int) -> [AssetRef] {
        (0..<count).map { AssetRef.preview(displayName: "IMG_\($0).dng") }
    }

    @Test("initial state is idle")
    func initialStateIsIdle() {
        let session = PanoMergeSession(stitcher: SynchronousMockStitcher())
        if case .idle = session.state { /* pass */ }
        else { Issue.record("Expected idle, got \(session.state)") }
    }

    @Test("start() with <2 assets is a no-op")
    func startNeedsAtLeastTwo() async {
        let session = PanoMergeSession(stitcher: SynchronousMockStitcher())
        session.start(assets: makeAssets(1))
        // State should remain idle — the guard fires before any async work.
        if case .idle = session.state { /* pass */ }
        else { Issue.record("Expected idle after start with 1 asset, got \(session.state)") }
    }

    @Test("successful run ends in done state")
    func successfulRunEndsDone() async throws {
        let stitcher = SynchronousMockStitcher()
        let session = PanoMergeSession(stitcher: stitcher)
        session.start(assets: makeAssets(3))

        // Yield to the Task so the synchronous stitcher can finish.
        var iterations = 0
        while session.isRunning && iterations < 10000 {
            await Task.yield()
            iterations += 1
        }

        guard case .done(let result) = session.state else {
            Issue.record("Expected done, got \(session.state)")
            return
        }
        #expect(!result.reportSummary.isEmpty)
    }

    @Test("a run that fell back to classical finishes done, carrying the note (#5487)")
    func classicalFallbackRunEndsDoneWithNote() async throws {
        let stitcher = SynchronousMockStitcher()
        stitcher.matcher = .classicalFallback(reason: "ONNX Runtime missing")
        let session = PanoMergeSession(stitcher: stitcher)
        session.start(assets: makeAssets(2))

        var iterations = 0
        while session.isRunning && iterations < 10000 {
            await Task.yield()
            iterations += 1
        }

        guard case .done(let result) = session.state else {
            Issue.record("Expected done, got \(session.state)")
            return
        }
        #expect(result.matcher.engine == .classical)
        #expect(result.matcher.note != nil)
    }

    @Test("a matcher fallback names this device only for a stitch that ran on it")
    func fallbackNoteNamesThisDeviceOnlyWhenTheStitchRanHere() {
        let fallback = PanoMatcherOutcome.classicalFallback(reason: "models missing")
        #expect(fallback.note(onThisDevice: true)?.hasSuffix("on this device.") == true)
        #expect(fallback.note == fallback.note(onThisDevice: true))
        let elsewhere = fallback.note(onThisDevice: false)
        #expect(elsewhere?.contains("classical matcher") == true)
        #expect(elsewhere?.contains("this device") == false)
        #expect(PanoMatcherOutcome.used(.classical).note(onThisDevice: false) == nil)
    }

    @Test("failed run ends in error state")
    func failedRunEndsError() async throws {
        let stitcher = SynchronousMockStitcher()
        stitcher.shouldFail = true
        let session = PanoMergeSession(stitcher: stitcher)
        session.start(assets: makeAssets(2))

        var iterations = 0
        while session.isRunning && iterations < 10000 {
            await Task.yield()
            iterations += 1
        }

        guard case .error = session.state else {
            Issue.record("Expected error, got \(session.state)")
            return
        }
    }

    @Test("cancel() returns to idle")
    func cancelReturnsIdle() async throws {
        let stitcher = SynchronousMockStitcher()
        let session = PanoMergeSession(stitcher: stitcher)
        session.start(assets: makeAssets(4))
        session.cancel()

        if case .idle = session.state { /* pass */ }
        else { Issue.record("Expected idle after cancel, got \(session.state)") }
        #expect(!session.isRunning)
    }

    @Test("reset() from done returns to idle")
    func resetFromDone() async throws {
        let stitcher = SynchronousMockStitcher()
        let session = PanoMergeSession(stitcher: stitcher)
        session.start(assets: makeAssets(2))

        var iterations = 0
        while session.isRunning && iterations < 10000 {
            await Task.yield()
            iterations += 1
        }

        session.reset()
        if case .idle = session.state { /* pass */ }
        else { Issue.record("Expected idle after reset, got \(session.state)") }
    }

    @Test("isRunning is false when idle")
    func isRunningFalseWhenIdle() {
        let session = PanoMergeSession(stitcher: SynchronousMockStitcher())
        #expect(!session.isRunning)
    }

    // MARK: - Cancel-on-dismiss (issue #4 / AppShell.swift:709)

    /// Regression guard for the "leak on system-gesture dismiss" bug.
    ///
    /// `AppShell.dismissPanoramaMerge()` is the single exit point for ALL
    /// dismissal paths (Cancel button, Done button, swipe-down, Escape).
    /// This test verifies that `session.cancel()` — exactly what
    /// `dismissPanoramaMerge()` does — immediately:
    ///   1. Invokes `stitcher.cancel()` (counted by the spy).
    ///   2. Transitions `session.state` to `.idle`.
    ///   3. Reports `session.isRunning == false`.
    ///
    /// Implementation note: `cancel()` is synchronous on `@MainActor`.
    /// We do not need to await anything to confirm the effect — both the
    /// state transition and the spy-count update are synchronous.
    @Test("cancel() on dismiss stops an in-flight stitch")
    func cancelOnDismissStopsInFlightStitch() {
        let spy = CancellableSpyStitcher()
        let session = PanoMergeSession(stitcher: spy)

        // start() sets state = .running(...) synchronously, then launches
        // an unstructured Task.  We're on @MainActor so the Task hasn't
        // been scheduled to run yet.
        session.start(assets: makeAssets(3))
        #expect(session.isRunning, "session should be .running after start()")

        // Simulate AppShell.dismissPanoramaMerge() calling session.cancel().
        // cancel() is synchronous on @MainActor: it calls stitcher.cancel()
        // and sets state = .idle before returning.
        session.cancel()

        #expect(!session.isRunning, "session must not be running after cancel")
        if case .idle = session.state { /* pass */ }
        else { Issue.record("Expected idle after cancel-on-dismiss, got \(session.state)") }
        #expect(spy.cancelCallCount >= 1, "stitcher.cancel() must be invoked")
    }
}

// MARK: - CancellableSpyStitcher

/// Stitcher spy that records how many times `cancel()` is called.
///
/// `stitch` immediately throws `CancellationError` so the unstructured
/// Task launched by PanoMergeSession.start() exits promptly.
/// The test assertions all run synchronously on @MainActor before the
/// Task is scheduled, so the spy never needs to suspend.
/// PanoMergeSession's generation counter prevents the early throw from
/// overwriting the post-cancel `.idle` state.
private final class CancellableSpyStitcher: PanoStitching {
    nonisolated(unsafe) private(set) var cancelCallCount: Int = 0

    func cancel() {
        cancelCallCount += 1
    }

    func stitch(
        assets: [AssetRef],
        options: PanoOptions,
        alignment: PanoAlignment?,
        maxCanvasPixels: Int?,
        progress: @escaping @MainActor (PanoStage, Double) -> Void
    ) async throws -> PanoResult {
        // Yield once so this Task is properly "started" in the cooperative
        // scheduler, then exit cleanly.  The generation counter in
        // PanoMergeSession means this throw never touches session.state.
        await Task.yield()
        throw CancellationError()
    }
    func preview(
        assets: [AssetRef],
        options: PanoOptions,
        alignment: PanoAlignment?,
        progress: @escaping @MainActor (PanoStage, Double) -> Void
    ) async throws -> PanoPreview {
        await Task.yield()
        throw CancellationError()
    }
}
