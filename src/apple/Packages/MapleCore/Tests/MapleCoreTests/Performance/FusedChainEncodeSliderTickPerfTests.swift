// FusedChainEncodeSliderTickPerfTests.swift — #2092 fused-path perf bench.
//
// Sibling of `SliderTickPerfTests` (exposure-drag baseline). #2092 fuses
// `applySceneLinearChainViaFFI` + `encodeDisplayViaFFI` into a single
// FFI call (`maple_apply_chain_and_encode_display_f32`) whenever nothing
// runs between them — see `ImageEditPipeline.applyChainAndEncodeViaFusedFFI`.
// "Nothing runs between them" used to require `MetalKernels.applySceneSharpen`
// / `applySceneNRColor` to be identity, i.e. `sharpenAmount` and `nrColor`
// both (numerically) zero. #1043 deleted those kernels — the Rust chain runs
// sharpen and nr_color itself now — so the gap is empty at every slider
// state and the fusion always engages.
//
// This bench still drags with sharpen/nr_color pinned at zero, which keeps
// its numbers comparable to the #2092 authorship runs quoted below and keeps
// the two spatial stages (tens of ms of CPU work each) out of the measurement
// so it stays a bench of the FFI round trip rather than of NLM denoising.
//
// Two arms, same tick loop, gated by `MAPLE_DISABLE_FUSED_CHAIN_ENCODE`:
//
//   • Fused (default): the #2092 gate is live. One FFI round trip per tick
//     instead of two, and no intermediate CIImage wrap/readback between
//     them.
//   • Two-step (`MAPLE_DISABLE_FUSED_CHAIN_ENCODE=1`): the exact pre-#2092
//     code path, on the SAME build — not a stale git ref — so the two
//     numbers are directly comparable.
//
// Run:
//
//   MAPLE_PERF=1 swift test --filter FusedChainEncodeSliderTickPerfTests
//
//   # measure the pre-fusion (two-step) baseline on this same build
//   MAPLE_PERF=1 MAPLE_DISABLE_FUSED_CHAIN_ENCODE=1 \
//     swift test --filter FusedChainEncodeSliderTickPerfTests
//
// Skip-passes when the reference RAW fixture is absent (matches the
// exposure bench convention).

import XCTest
import CoreImage
import CoreGraphics
@testable import MapleCore
@testable import MapleRender

#if canImport(Metal)
import Metal
#endif

final class FusedChainEncodeSliderTickPerfTests: XCTestCase {

    /// Fused-path ceiling — enforced against the measured mean with the
    /// fusion enabled (sharpen and nr_color both zero). Authorship numbers
    /// (#2092, M-series, 6 clean runs): fused means 27.90-31.39 ms, vs
    /// 40.07 / 40.24 / 43.23 ms with the fusion force-disabled on the SAME
    /// build (`MAPLE_DISABLE_FUSED_CHAIN_ENCODE=1`). 38 ms clears the worst
    /// clean fused mean (31.39) by ~21% — deliberately TIGHTER than the
    /// usual ~30% jitter margin (which would put it at ~41 ms), because
    /// ~41 ms sits above the two-step baseline's own 40 ms floor and a
    /// regression that silently re-introduced the second FFI round trip
    /// would then slip through; 38 ms keeps the gate strictly between the
    /// two bands. One-way ratchet — future wins lower it, never raise it
    /// (#1959 policy).
    private static let fusedCacheHitCeilingMs: Double = 38.0

    /// Machine-INDEPENDENT regression gate (#2113). The absolute
    /// `fusedCacheHitCeilingMs` above is machine-dependent; this ratio
    /// asserts the #2095 fusion win as meanFUSED / meanTWO-STEP measured in
    /// the SAME run — both arms share the machine, so the ratio is immune to
    /// absolute machine speed. Toggling ONLY the fused gate (input cache
    /// stays ON in both arms) isolates the fusion fix: a regression where
    /// the fused path silently stops engaging (re-introducing the second FFI
    /// round trip) pushes the fused arm up to the two-step arm and the ratio
    /// toward 1.0.
    ///
    /// Basis (100MP reference, Apple M5 Max, from
    /// docs/superpowers/perf/2026-07-19-100mp-instrument-pass.md §1b): fused
    /// ON mean 25.3 ms vs fused OFF (two-step, input cache still on) mean
    /// 36.2 ms → measured ratio ≈ 0.70. The two-step arm is the noisier of
    /// the two (its band spans ~33–42 ms), so the ceiling is set to 0.85 —
    /// above the 0.70 measurement with margin for that noise, yet below 1.0
    /// so a lost-fusion regression still trips it. One-way ratchet.
    private static let fusionRatioCeiling: Double = 0.85

    func testExposureSliderTickFusedChainEncode() async throws {
        guard ProcessInfo.processInfo.environment["MAPLE_PERF"] == "1" else {
            throw XCTSkip(
                "Set MAPLE_PERF=1 to run perf benches " +
                "(default `swift test` runs skip the slow harness)."
            )
        }
        guard let fixtureURL = SliderTickPerfHarness.resolveFixture() else {
            throw XCTSkip(
                "No RAW fixture available — looked for " +
                "test-fixtures/raws/dji-mavic3pro-100mp.dng and test_0017.dng. " +
                "CI without fixtures skip-passes."
            )
        }

        let pipeline = ImageEditPipeline()
        let asset = AssetRef(url: fixtureURL)
        guard let decodeResult = await pipeline.decodeSceneLinear(
            asset: asset,
            quality: .preview,
            xmpPath: nil
        ) else {
            throw XCTSkip(
                "decodeSceneLinear returned nil for \(fixtureURL.lastPathComponent) " +
                "(likely an unsupported RAW format in this build of rawler)."
            )
        }
        let decoded = decodeResult.image

        let asShot: ImageEditPipeline.AsShotWB? = {
            guard let meta = ImageMetadataReader.readAsShotWB(from: fixtureURL) else {
                return nil
            }
            return ImageEditPipeline.AsShotWB(
                temperature: meta.temperature,
                tint: meta.tint
            )
        }()

        let ctx = SliderTickPerfHarness.makeCIContext()
        #if canImport(Metal)
        let device = MTLCreateSystemDefaultDevice()
        let commandQueue = device?.makeCommandQueue()
        let destTexture = SliderTickPerfHarness.makeDestinationTexture(
            device: device, size: SliderTickPerfHarness.viewportSize
        )
        #else
        let device: MTLDevice? = nil
        let commandQueue: MTLCommandQueue? = nil
        let destTexture: MTLTexture? = nil
        #endif

        // Two arms, SAME build + SAME machine, measured back to back: the
        // #2095 fused chain+encode path ON (production default, one FFI
        // round trip per tick) and OFF (the exact pre-#2095 two-step path,
        // `applySceneLinearChainViaFFI` + `encodeDisplayViaFFI`). The
        // `_testSetFusedChainEncodeEnabled` hook overrides the init-time env
        // kill-switch at runtime so both arms run in ONE process. sharpen /
        // nr_color stay pinned at zero so the fusion gate holds throughout
        // the ON arm; exposure sweeps so `sceneLinearChainCache` (#661)
        // misses every tick and the FFI genuinely runs. The input cache and
        // chain cache are PINNED ON in both arms (only the fused gate
        // differs), so the ratio isolates the fusion win regardless of the
        // runner's env vars — see the `runArm` pinning below.
        let makeFusedModel: (Int) -> AdjustmentModel = { i in
            let t = Double(i) / Double(SliderTickPerfHarness.tickCount - 1)
            var model = AdjustmentModel.default
            model.sharpenAmount = 0.0
            model.nrColor = 0.0
            model.exposure = -1.0 + 2.0 * t
            return model
        }

        // HERMETICITY (#2113 / Copilot #2115): pin every non-varied gate to
        // a fixed state in BOTH arms so the ratio isolates the fusion win and
        // is identical regardless of the runner's MAPLE_DISABLE_* env vars;
        // reset all three hooks to nil in `defer` so nothing leaks.
        defer {
            ImageEditPipeline._testSetFusedChainEncodeEnabled(nil)
            pipeline.ffiInputBufferCache._testSetEnabled(nil)
            pipeline.sceneLinearChainCache._testSetEnabled(nil)
        }

        func runArm(fusionEnabled: Bool) -> SliderTickPerfHarness.DragStats {
            // Varied fix — the #2095 fusion gate.
            ImageEditPipeline._testSetFusedChainEncodeEnabled(fusionEnabled)
            // Pinned: input cache ON in BOTH arms. This is exactly Copilot's
            // point — the fused and two-step paths both consume the cached
            // scene-linear readback, so it must be equal on both sides for the
            // ratio to isolate fusion. Forcing it ON (not `invalidate`, which
            // would leave a runner's MAPLE_DISABLE_FFI_INPUT_CACHE=1 in
            // effect) also drops the slot, so each arm starts clean.
            pipeline.ffiInputBufferCache._testSetEnabled(true)
            // Pinned: #661 chain cache ON (production default). The exposure
            // sweep makes it MISS every tick in both arms regardless, so the
            // FFI genuinely runs; pinning it ON keeps a runner's
            // MAPLE_DISABLE_FFI_CACHE from mattering and drops the slot.
            pipeline.sceneLinearChainCache._testSetEnabled(true)
            return SliderTickPerfHarness.measureDrag(
                pipeline: pipeline,
                decoded: decoded,
                wbFrame: decodeResult.wbFrame,
                asShot: asShot,
                assetID: asset.id,
                ctx: ctx,
                device: device,
                commandQueue: commandQueue,
                destinationTexture: destTexture,
                makeModel: makeFusedModel
            )
        }

        // Fusion ON first (production default = the absolute-ceiling/report
        // arm), then OFF. The `defer` above restores every gate to its env
        // default.
        let statsOn = runArm(fusionEnabled: true)
        let statsOff = runArm(fusionEnabled: false)

        let ratio = statsOn.mean / statsOff.mean
        let fixture = fixtureURL.lastPathComponent
        let summary = String(
            format: "[slider-tick-perf fused-chain-encode] " +
                    "fixture=%@ ticks=%d viewport=%dx%d " +
                    "mean=%.2fms p50=%.2fms p95=%.2fms max=%.2fms " +
                    "(process=%.2fms render=%.2fms) " +
                    "two-step-mean=%.2fms ratio(fused/two-step)=%.3f (ceiling=%.2f) " +
                    "spec(target=%.0fms hard=%.0fms) ceiling=%.0fms",
            fixture,
            SliderTickPerfHarness.tickCount,
            Int(SliderTickPerfHarness.viewportSize.width),
            Int(SliderTickPerfHarness.viewportSize.height),
            statsOn.mean, statsOn.p50, statsOn.p95, statsOn.max,
            statsOn.meanProcess, statsOn.meanRender,
            statsOff.mean, ratio, Self.fusionRatioCeiling,
            SliderTickPerfHarness.specTargetMs,
            SliderTickPerfHarness.specHardLimitMs,
            Self.fusedCacheHitCeilingMs
        )
        FileHandle.standardError.write(Data((summary + "\n").utf8))

        // Machine-INDEPENDENT gate (#2113): the fused arm must be at most
        // `fusionRatioCeiling` × the two-step arm. Both ran on this machine
        // in this run, so the ratio is immune to machine speed.
        let ratioText = String(format: "%.3f", ratio)
        let onMeanText = String(format: "%.2f", statsOn.mean)
        let offMeanText = String(format: "%.2f", statsOff.mean)
        let ratioCeilingText = String(format: "%.2f", Self.fusionRatioCeiling)
        let ratioMessage =
            "Fused/two-step ratio \(ratioText) " +
            "(fused \(onMeanText) ms / two-step \(offMeanText) ms) " +
            "exceeds the \(ratioCeilingText) ceiling — the #2095 fusion gate " +
            "(sharpenAmount/nrColor identity check) is no longer engaging, so " +
            "the second FFI round trip is back. Log `applyChainAndEncodeViaFusedFFI` " +
            "call count before relaxing this ratio."
        XCTAssertLessThan(ratio, Self.fusionRatioCeiling, ratioMessage)

        // Absolute fused-path ceiling (unchanged, machine-DEPENDENT) —
        // asserted against the production-default (fused ON) arm, kept as the
        // loose backstop it already was.
        XCTAssertLessThan(
            statsOn.mean, Self.fusedCacheHitCeilingMs,
            "Mean fused-chain-encode tick time \(String(format: "%.2f", statsOn.mean)) ms " +
            "exceeds the \(String(format: "%.0f", Self.fusedCacheHitCeilingMs)) ms ceiling " +
            "— verify the #2092 fusion gate (sharpenAmount/nrColor identity check) " +
            "is actually engaging (log `applyChainAndEncodeViaFusedFFI` call count)."
        )
    }
}
