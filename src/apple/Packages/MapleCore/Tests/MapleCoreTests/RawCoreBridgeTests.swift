// RawCoreBridgeTests.swift — verifies the Apple-GPU strip helper (moved
// from Rust into the Swift binding under ticket #124) zeros the right
// fields, keeps the right ones, and produces an XMP that round-trips
// through `XMPParser` back to the same stripped model.

import Foundation
import XCTest
@testable import MapleCore

final class RawCoreBridgeTests: XCTestCase {

    /// Sample model with every field perturbed away from defaults so we
    /// can detect both "wasn't stripped" and "shouldn't have been
    /// stripped" mistakes in one test.
    private func sampleModel() -> AdjustmentModel {
        AdjustmentModel(
            temperature: 5200,
            tint: 8,
            exposure: 1.5,
            brightness: 22,
            contrast: 25,
            highlights: -40,
            shadows: 30,
            whites: 12,
            blacks: -15,
            parametricHighlights: 10,
            parametricLights: -8,
            parametricDarks: 6,
            parametricShadows: -12,
            vibrance: 20,
            saturation: -10,
            richness: 37.25,
            clarity: 35,
            texture: 12,
            dehaze: 18,
            sharpenAmount: 70,
            sharpenRadius: 1.5,
            sharpenDetail: 60,
            sharpenMasking: 20,
            captureSharpeningAmount: 55,
            captureSharpeningSigma: 1.5,
            nrLuminance: 18,
            nrColor: 33,
            vignetteAmount: -30,
            vignetteFeather: 70,
            grainAmount: 40,
            grainSize: 35,
            grainRoughness: 80,
            splitToneShadowHue: 210,
            splitToneShadowSaturation: 40,
            splitToneHighlightHue: 60,
            splitToneHighlightSaturation: 30,
            splitToneBalance: 25,
            hueAdjustmentRed: 11,
            hueAdjustmentOrange: -12,
            hueAdjustmentYellow: 13,
            hueAdjustmentGreen: -14,
            hueAdjustmentAqua: 15,
            hueAdjustmentBlue: -16,
            hueAdjustmentPurple: 17,
            hueAdjustmentMagenta: -18,
            saturationAdjustmentRed: 21,
            saturationAdjustmentOrange: -22,
            saturationAdjustmentYellow: 23,
            saturationAdjustmentGreen: -24,
            saturationAdjustmentAqua: 25,
            saturationAdjustmentBlue: -26,
            saturationAdjustmentPurple: 27,
            saturationAdjustmentMagenta: -28,
            luminanceAdjustmentRed: 31,
            luminanceAdjustmentOrange: -32,
            luminanceAdjustmentYellow: 33,
            luminanceAdjustmentGreen: -34,
            luminanceAdjustmentAqua: 35,
            luminanceAdjustmentBlue: -36,
            luminanceAdjustmentPurple: 37,
            luminanceAdjustmentMagenta: -38,
            blackWhite: .on,
            grayMixerRed: 41,
            grayMixerOrange: -42,
            grayMixerYellow: 43,
            grayMixerGreen: -44,
            grayMixerAqua: 45,
            grayMixerBlue: -46,
            grayMixerPurple: 47,
            grayMixerMagenta: -48,
            highlightRecovery: .blend,
            autoExposure: .off
        )
    }

    func test_strip_zeroes_chain_replayed_fields() {
        let stripped = RawCoreBridge.stripAppleGPUStages(sampleModel())
        let d = AdjustmentModel()
        // White balance
        XCTAssertEqual(stripped.temperature, d.temperature)
        XCTAssertEqual(stripped.tint, d.tint)
        // Scene tone controls + AgX contrast. brightness (#1102) is a
        // scene_tone_controls input the decode AND chain both bake — #1916
        // added it to the strip.
        XCTAssertEqual(stripped.exposure, d.exposure)
        XCTAssertEqual(stripped.brightness, d.brightness)
        XCTAssertEqual(stripped.contrast, d.contrast)
        XCTAssertEqual(stripped.highlights, d.highlights)
        XCTAssertEqual(stripped.shadows, d.shadows)
        XCTAssertEqual(stripped.whites, d.whites)
        XCTAssertEqual(stripped.blacks, d.blacks)
        // Parametric tone curve (#273) — tone_curves stage, run by both
        // decode and chain (#1916 added it to the strip).
        XCTAssertEqual(stripped.parametricHighlights, d.parametricHighlights)
        XCTAssertEqual(stripped.parametricLights, d.parametricLights)
        XCTAssertEqual(stripped.parametricDarks, d.parametricDarks)
        XCTAssertEqual(stripped.parametricShadows, d.parametricShadows)
        // Presence
        XCTAssertEqual(stripped.vibrance, d.vibrance)
        XCTAssertEqual(stripped.saturation, d.saturation)
        XCTAssertEqual(stripped.richness, d.richness)
        XCTAssertEqual(stripped.clarity, d.clarity)
        XCTAssertEqual(stripped.texture, d.texture)
        XCTAssertEqual(stripped.dehaze, d.dehaze)
        // HSL 8-band hue/sat/lum (#1112) — hsl stage, run by both decode
        // and chain (#1916 added all 24 bands to the strip).
        XCTAssertEqual(stripped.hueAdjustmentRed, d.hueAdjustmentRed)
        XCTAssertEqual(stripped.hueAdjustmentOrange, d.hueAdjustmentOrange)
        XCTAssertEqual(stripped.hueAdjustmentYellow, d.hueAdjustmentYellow)
        XCTAssertEqual(stripped.hueAdjustmentGreen, d.hueAdjustmentGreen)
        XCTAssertEqual(stripped.hueAdjustmentAqua, d.hueAdjustmentAqua)
        XCTAssertEqual(stripped.hueAdjustmentBlue, d.hueAdjustmentBlue)
        XCTAssertEqual(stripped.hueAdjustmentPurple, d.hueAdjustmentPurple)
        XCTAssertEqual(stripped.hueAdjustmentMagenta, d.hueAdjustmentMagenta)
        XCTAssertEqual(stripped.saturationAdjustmentRed, d.saturationAdjustmentRed)
        XCTAssertEqual(stripped.saturationAdjustmentOrange, d.saturationAdjustmentOrange)
        XCTAssertEqual(stripped.saturationAdjustmentYellow, d.saturationAdjustmentYellow)
        XCTAssertEqual(stripped.saturationAdjustmentGreen, d.saturationAdjustmentGreen)
        XCTAssertEqual(stripped.saturationAdjustmentAqua, d.saturationAdjustmentAqua)
        XCTAssertEqual(stripped.saturationAdjustmentBlue, d.saturationAdjustmentBlue)
        XCTAssertEqual(stripped.saturationAdjustmentPurple, d.saturationAdjustmentPurple)
        XCTAssertEqual(stripped.saturationAdjustmentMagenta, d.saturationAdjustmentMagenta)
        XCTAssertEqual(stripped.luminanceAdjustmentRed, d.luminanceAdjustmentRed)
        XCTAssertEqual(stripped.luminanceAdjustmentOrange, d.luminanceAdjustmentOrange)
        XCTAssertEqual(stripped.luminanceAdjustmentYellow, d.luminanceAdjustmentYellow)
        XCTAssertEqual(stripped.luminanceAdjustmentGreen, d.luminanceAdjustmentGreen)
        XCTAssertEqual(stripped.luminanceAdjustmentAqua, d.luminanceAdjustmentAqua)
        XCTAssertEqual(stripped.luminanceAdjustmentBlue, d.luminanceAdjustmentBlue)
        XCTAssertEqual(stripped.luminanceAdjustmentPurple, d.luminanceAdjustmentPurple)
        XCTAssertEqual(stripped.luminanceAdjustmentMagenta, d.luminanceAdjustmentMagenta)
        // Black & white mix (#276) — same `hsl` stage as the 24 bands
        // above, run by both decode and chain.
        XCTAssertEqual(stripped.blackWhite, d.blackWhite)
        XCTAssertEqual(stripped.grayMixerRed, d.grayMixerRed)
        XCTAssertEqual(stripped.grayMixerOrange, d.grayMixerOrange)
        XCTAssertEqual(stripped.grayMixerYellow, d.grayMixerYellow)
        XCTAssertEqual(stripped.grayMixerGreen, d.grayMixerGreen)
        XCTAssertEqual(stripped.grayMixerAqua, d.grayMixerAqua)
        XCTAssertEqual(stripped.grayMixerBlue, d.grayMixerBlue)
        XCTAssertEqual(stripped.grayMixerPurple, d.grayMixerPurple)
        XCTAssertEqual(stripped.grayMixerMagenta, d.grayMixerMagenta)
        // Vignette (#1109) — vignette stage, run by both decode and chain.
        // amount 0 short-circuits the stage; feather rides to its 50 default.
        XCTAssertEqual(stripped.vignetteAmount, d.vignetteAmount)
        XCTAssertEqual(stripped.vignetteFeather, d.vignetteFeather)
        // Noise reduction. nrLuminance default is 0, so the strip leaving
        // it at the default also leaves it at 0 (decode early-exits).
        XCTAssertEqual(stripped.nrLuminance, d.nrLuminance)
        XCTAssertEqual(stripped.nrLuminance, 0)
        // nrColor / sharpenAmount are forced to LITERAL 0 (#973), NOT the
        // 25 / 40 model defaults. Their defaults are non-zero and the Rust
        // decode only early-exits below 1e-3, so defaulting would run the
        // stage in the decode AND have Metal re-apply it post-AgX (a
        // ~9.3 s double-apply / over-process). Assert 0 explicitly so a
        // future reader doesn't "fix" the strip back to `d.nrColor` /
        // `d.sharpenAmount`.
        XCTAssertEqual(stripped.nrColor, 0)
        XCTAssertNotEqual(stripped.nrColor, d.nrColor,
                          "nrColor must be zeroed, not defaulted (#973)")
        // Sharpen amount only (radius / detail / masking are read by
        // Metal, not the chain, and Rust decode ignores them — kept as
        // pass-through for completeness; see test_strip_preserves_*).
        XCTAssertEqual(stripped.sharpenAmount, 0)
        XCTAssertNotEqual(stripped.sharpenAmount, d.sharpenAmount,
                          "sharpenAmount must be zeroed, not defaulted (#973)")
    }

    func test_strip_preserves_apple_irreplaceable_fields() {
        let original = sampleModel()
        let stripped = RawCoreBridge.stripAppleGPUStages(original)
        // highlightRecovery is pre-DCP — no Apple Metal equivalent.
        XCTAssertEqual(stripped.highlightRecovery, original.highlightRecovery)
        // autoExposure (#1387) is a decode-baked scalar gain — no Apple
        // Metal live re-apply, same story as highlightRecovery above.
        XCTAssertEqual(stripped.autoExposure, original.autoExposure)
        // captureSharpening* run inside the Rust decode (post-DCP) and have
        // no Apple Metal equivalent — kept so the live slider value reaches
        // the FFI decode.
        XCTAssertEqual(stripped.captureSharpeningAmount, original.captureSharpeningAmount)
        XCTAssertEqual(stripped.captureSharpeningSigma, original.captureSharpeningSigma)
    }

    /// #4737 — the stripped model is the decoded-image cache key
    /// (`RenderActor.bakedModel`, `RenderActor+Export`). Rust's
    /// `prefix_policy!` neutralises every field below; Swift did not, so a
    /// grain / split-tone / colour-grade / film / display-curve / sharpen-
    /// radius edit changed the key and forced a full RAW re-decode on the
    /// next refine or sized export — seconds on 100 MP — although the decode
    /// never applies any of them (they are post-AgX or Metal-only).
    func test_strip_neutralises_every_field_rust_prefix_policy_neutralises() {
        var authored = sampleModel()
        authored.parametricShadowSplit = 10
        authored.parametricMidtoneSplit = 40
        authored.parametricHighlightSplit = 90
        authored.toneCurveMode = .ratioPreserving
        authored.displayToneCurveLuma = ToneCurve(points: [(0, 0), (0.4, 0.6), (1, 1)])
        authored.displayToneCurveRed = authored.displayToneCurveLuma
        authored.displayToneCurveGreen = authored.displayToneCurveLuma
        authored.displayToneCurveBlue = authored.displayToneCurveLuma
        authored.colorGradeShadowLuminance = 12
        authored.colorGradeMidtoneHue = 200
        authored.colorGradeMidtoneSaturation = 30
        authored.colorGradeMidtoneLuminance = -8
        authored.colorGradeHighlightLuminance = 9
        authored.colorGradeGlobalHue = 45
        authored.colorGradeGlobalSaturation = 15
        authored.colorGradeGlobalLuminance = -3
        authored.filmLook = "kodachrome"
        authored.filmStrength = 60
        authored.wbMethod = .diagonalRec2020

        let stripped = RawCoreBridge.stripAppleGPUStages(authored)
        let d = AdjustmentModel()

        XCTAssertEqual(stripped.parametricShadowSplit, d.parametricShadowSplit)
        XCTAssertEqual(stripped.parametricMidtoneSplit, d.parametricMidtoneSplit)
        XCTAssertEqual(stripped.parametricHighlightSplit, d.parametricHighlightSplit)
        XCTAssertEqual(stripped.toneCurveMode, d.toneCurveMode)
        XCTAssertEqual(stripped.displayToneCurveLuma, d.displayToneCurveLuma)
        XCTAssertEqual(stripped.displayToneCurveRed, d.displayToneCurveRed)
        XCTAssertEqual(stripped.displayToneCurveGreen, d.displayToneCurveGreen)
        XCTAssertEqual(stripped.displayToneCurveBlue, d.displayToneCurveBlue)
        XCTAssertEqual(stripped.splitToneShadowHue, d.splitToneShadowHue)
        XCTAssertEqual(stripped.splitToneShadowSaturation, d.splitToneShadowSaturation)
        XCTAssertEqual(stripped.splitToneHighlightHue, d.splitToneHighlightHue)
        XCTAssertEqual(stripped.splitToneHighlightSaturation, d.splitToneHighlightSaturation)
        XCTAssertEqual(stripped.splitToneBalance, d.splitToneBalance)
        XCTAssertEqual(stripped.colorGradeShadowLuminance, d.colorGradeShadowLuminance)
        XCTAssertEqual(stripped.colorGradeMidtoneHue, d.colorGradeMidtoneHue)
        XCTAssertEqual(stripped.colorGradeMidtoneSaturation, d.colorGradeMidtoneSaturation)
        XCTAssertEqual(stripped.colorGradeMidtoneLuminance, d.colorGradeMidtoneLuminance)
        XCTAssertEqual(stripped.colorGradeHighlightLuminance, d.colorGradeHighlightLuminance)
        XCTAssertEqual(stripped.colorGradeGlobalHue, d.colorGradeGlobalHue)
        XCTAssertEqual(stripped.colorGradeGlobalSaturation, d.colorGradeGlobalSaturation)
        XCTAssertEqual(stripped.colorGradeGlobalLuminance, d.colorGradeGlobalLuminance)
        XCTAssertEqual(stripped.grainAmount, d.grainAmount)
        XCTAssertEqual(stripped.grainSize, d.grainSize)
        XCTAssertEqual(stripped.grainRoughness, d.grainRoughness)
        XCTAssertEqual(stripped.filmLook, d.filmLook)
        XCTAssertEqual(stripped.filmStrength, d.filmStrength)
        XCTAssertEqual(stripped.sharpenRadius, d.sharpenRadius)
        XCTAssertEqual(stripped.sharpenDetail, d.sharpenDetail)
        XCTAssertEqual(stripped.sharpenMasking, d.sharpenMasking)
        XCTAssertEqual(stripped.wbMethod, d.wbMethod)
    }

    func test_strip_is_idempotent() {
        let once = RawCoreBridge.stripAppleGPUStages(sampleModel())
        let twice = RawCoreBridge.stripAppleGPUStages(once)
        XCTAssertEqual(once, twice)
    }

    func test_withStrippedXMP_nil_input_passes_nil_through() throws {
        var observed: URL? = URL(fileURLWithPath: "/sentinel")
        try RawCoreBridge.withStrippedXMP(nil) { url in
            observed = url
        }
        XCTAssertNil(observed, "nil input must pass nil to body — FFI treats null as default model")
    }

    func test_withStrippedXMP_writes_temp_file_with_stripped_model_and_cleans_up() throws {
        // Write a real XMP at the input URL.
        let original = sampleModel()
        let originalXML = XMPSerializer.serialize(model: original, culling: CullingState())
        let inputURL = FileManager.default.temporaryDirectory
            .appendingPathComponent("rawcorebridge-test-\(UUID().uuidString).xmp")
        try originalXML.write(to: inputURL, atomically: true, encoding: .utf8)
        defer { try? FileManager.default.removeItem(at: inputURL) }

        // Capture the temp URL the helper hands the body and verify it
        // exists / round-trips correctly while body is running.
        var capturedTemp: URL?
        try RawCoreBridge.withStrippedXMP(inputURL) { tempURL in
            capturedTemp = tempURL
            guard let tempURL else {
                XCTFail("expected a temp XMP URL, got nil")
                return
            }
            XCTAssertTrue(FileManager.default.fileExists(atPath: tempURL.path),
                          "temp XMP must exist while body runs")
            let tempXML = try String(contentsOf: tempURL, encoding: .utf8)
            let (parsed, _) = try XMPParser.parse(tempXML)
            XCTAssertEqual(parsed, RawCoreBridge.stripAppleGPUStages(original),
                           "temp XMP must round-trip to the stripped model")
        }
        // After the body returns, the temp file must be gone.
        if let capturedTemp {
            XCTAssertFalse(FileManager.default.fileExists(atPath: capturedTemp.path),
                           "temp XMP must be deleted on body return")
        } else {
            XCTFail("temp URL was never captured")
        }
    }

    func test_withStrippedModelXMP_uses_live_model_and_cleans_up() throws {
        var original = sampleModel()
        original.profile = .auto
        var expected = RawCoreBridge.stripAppleGPUStages(original)
        expected.profile = .neutral
        expected.look = .default

        var capturedTemp: URL?
        try RawCoreBridge.withStrippedModelXMP(
            original,
            profileOverride: .neutral
        ) { tempURL in
            capturedTemp = tempURL
            guard let tempURL else {
                return XCTFail("live-model strip must produce a temp XMP")
            }
            let xml = try String(contentsOf: tempURL, encoding: .utf8)
            let (parsed, _) = try XMPParser.parse(xml)
            XCTAssertEqual(parsed, expected)
        }

        guard let capturedTemp else {
            return XCTFail("temp URL was never captured")
        }
        XCTAssertFalse(FileManager.default.fileExists(atPath: capturedTemp.path))
    }

    /// #1387 — mirrors `test_withStrippedModelXMP_uses_live_model_and_cleans_up`
    /// for `autoExposureOverride`: the LIVE model's `autoExposure` (`.on`,
    /// carried unperturbed through `stripAppleGPUStages` since it's a KEPT
    /// field) must be overridden by the explicit override before the temp
    /// XMP is written, independent of — and alongside — `profileOverride`.
    func test_withStrippedModelXMP_appliesAutoExposureOverride() throws {
        var original = sampleModel()
        original.profile = .neutral
        original.autoExposure = .on
        var expected = RawCoreBridge.stripAppleGPUStages(original)
        expected.autoExposure = .off

        var capturedTemp: URL?
        try RawCoreBridge.withStrippedModelXMP(
            original,
            autoExposureOverride: .off
        ) { tempURL in
            capturedTemp = tempURL
            guard let tempURL else {
                return XCTFail("live-model strip must produce a temp XMP")
            }
            let xml = try String(contentsOf: tempURL, encoding: .utf8)
            let (parsed, _) = try XMPParser.parse(xml)
            XCTAssertEqual(parsed, expected)
        }

        guard let capturedTemp else {
            return XCTFail("temp URL was never captured")
        }
        XCTAssertFalse(FileManager.default.fileExists(atPath: capturedTemp.path))
    }
}
