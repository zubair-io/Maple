// WindowsFixtureModel — the Windows-shell analogue of
// `XMPCanonicalFormatTests.canonicalFixtureModel` (Swift) /
// `canonicalFixtureModel` (`xmp-canonical.spec.ts`, TypeScript): EVERY field
// the Windows model actually carries, set to a distinctive non-default
// value, so the writer's omit-at-default rule can't hide a field this suite
// forgot to exercise — including the 24 HSL band fields, the 8 GrayMixer
// bands, all eight tone curves and the local-adjustment stack, none of which are allowed to sit at a
// shared default (an earlier version of this fixture left 28 of these at
// their compiled-in defaults, which meant an omit-at-default bug in any of
// them was invisible to `XmpCanonicalEnvelopeTests`, `XmpRoundTripTests`, and
// `SidecarStoreRoundTripTests` alike). Cross-checked field-by-field against
// `AdjustmentState.cs` — see the verification note in the PR description for
// how.
//
// It is deliberately NOT the same field set as the two-platform golden in
// `docs/xmp-canonical-format.md` / `XMPCanonicalFormatTests.swift` /
// `xmp-canonical.spec.ts`. `AdjustmentState` (Models/AdjustmentState.cs) is a
// structural subset of the full cross-platform `AdjustmentModel`: no
// keywords (`dc:subject`) and no metadata block (title/creator/description/
// rights) — neither has a Windows editor surface yet. A byte-for-byte comparison against
// the cross-platform golden literal would therefore fail for reasons that
// are missing UI, not a broken serializer, which would bury any real
// divergence under noise. This fixture instead pins down everything Windows
// DOES model, at the same field values as the cross-platform golden wherever
// the field exists on both (temperature, tint, exposure, …) — same numbers,
// smaller field set — so the two suites stay easy to eyeball against each
// other without claiming an equivalence Windows can't back up yet.
//
// The tone-curve points are the two-platform golden's wire-domain values
// divided by 255 (`docs/xmp-canonical-format.md` § "Tone curves": every
// platform, Windows included since #3234, stores curve points in `[0, 1]`
// and rescales at the serializer boundary), written as `wire / 255.0` so
// the `rdf:li` text this fixture produces stays directly comparable to the
// golden document's.

using System.Collections.Generic;
using Maple.WinUI.Generated;
using Maple.WinUI.Models;
using Maple.WinUI.Services.Xmp;

namespace Maple.WinUI.Tests.Support
{
    internal static class WindowsFixtureModel
    {
        /// <summary>Every <see cref="AdjustmentState"/> field at a distinctive
        /// non-default value.</summary>
        public static AdjustmentState BuildAdjustments() => new()
        {
            Temperature = 5200,
            Tint = -14.5,
            WbMethod = WbMethod.DiagonalRec2020,
            // White-balance name + provenance (#2434): raw-core's sampled
            // pair (0.25, 0.75, version 1) plus a named illuminant. No
            // editor produces a Sampled pair carrying a preset name, but
            // every field here must sit off its default so the writer's
            // omit rule can't hide one; the writer's gating (the point
            // only with a derived Sampled source, the version only with
            // Auto/Sampled) is pinned by XmpWhiteBalanceProvenanceTests.
            WhiteBalancePreset = WhiteBalancePresets.Shade,
            WbSource = WbSource.Sampled,
            WbSampleX = 0.25,
            WbSampleY = 0.75,
            WbAlgorithmVersion = 1,
            Exposure = 0.5,
            Brightness = 6,
            Contrast = 12,
            Highlights = -30,
            Shadows = 25,
            Whites = 8,
            Blacks = -6,
            ParametricHighlights = 4,
            ParametricLights = -3,
            ParametricDarks = 2.5,
            ParametricShadows = -1,
            // Split points (#3223) at the two-platform golden's values.
            ParametricShadowSplit = 30,
            ParametricMidtoneSplit = 55.5,
            ParametricHighlightSplit = 80,
            Vibrance = 15,
            Saturation = -10,
            Richness = -37.25,
            Clarity = 20,
            Texture = 7,
            Dehaze = 5,
            SharpenAmount = 55,
            SharpenRadius = 1.4,
            SharpenDetail = 30,
            SharpenMasking = 12,
            CaptureSharpeningAmount = 35,
            CaptureSharpeningSigma = 0.8,
            NrLuminance = 18,
            NrColor = 30,
            ChromaPrefilter = 3,
            DeepDenoise = 9,
            HotPixelSuppression = ToggleMode.On,
            VignetteAmount = -20,
            VignetteFeather = 40,
            GrainAmount = 10,
            GrainSize = 30,
            GrainRoughness = 45,
            SplitToneShadowHue = 210,
            SplitToneShadowSaturation = 12,
            SplitToneHighlightHue = 45,
            SplitToneHighlightSaturation = 8,
            SplitToneBalance = -5,
            ColorGradeShadowLuminance = 3,
            ColorGradeMidtoneHue = 120,
            ColorGradeMidtoneSaturation = 14,
            ColorGradeMidtoneLuminance = -2,
            ColorGradeHighlightLuminance = 6,
            ColorGradeGlobalHue = 300,
            ColorGradeGlobalSaturation = 9,
            ColorGradeGlobalLuminance = 1,
            // All eight bands per HSL group, and both GrayMixer bands not
            // otherwise covered, ascending and distinct within each group —
            // every field non-default (so the writer's omit-at-default rule
            // can't hide one), and a value swapped between two bands (e.g. a
            // Red/Orange mapping bug) still shows up as a mismatch on the
            // affected band specifically, not silently as 0-equals-0.
            HueAdjustmentRed = 2,
            HueAdjustmentOrange = 4,
            HueAdjustmentYellow = 6,
            HueAdjustmentGreen = 8,
            HueAdjustmentAqua = 10,
            HueAdjustmentBlue = 12,
            HueAdjustmentPurple = 14,
            HueAdjustmentMagenta = 16,
            SaturationAdjustmentRed = 3,
            SaturationAdjustmentOrange = 6,
            SaturationAdjustmentYellow = 9,
            SaturationAdjustmentGreen = 12,
            SaturationAdjustmentAqua = 15,
            SaturationAdjustmentBlue = 18,
            SaturationAdjustmentPurple = 21,
            SaturationAdjustmentMagenta = 24,
            LuminanceAdjustmentRed = -3,
            LuminanceAdjustmentOrange = -6,
            LuminanceAdjustmentYellow = -9,
            LuminanceAdjustmentGreen = -12,
            LuminanceAdjustmentAqua = -15,
            LuminanceAdjustmentBlue = -18,
            LuminanceAdjustmentPurple = -21,
            LuminanceAdjustmentMagenta = -24,
            BlackWhite = ToggleMode.On,
            GrayMixerRed = 5,
            GrayMixerOrange = 10,
            GrayMixerYellow = 15,
            GrayMixerGreen = 20,
            GrayMixerAqua = 25,
            GrayMixerBlue = 30,
            GrayMixerPurple = 35,
            GrayMixerMagenta = 40,
            ToneCurveLuma = new List<CurvePoint>
            {
                new(0, 0), new(127.5 / 255.0, 140.25 / 255.0), new(1, 1),
            },
            ToneCurveRed = new List<CurvePoint>
            {
                new(0, 0), new(64 / 255.0, 90 / 255.0), new(1, 1),
            },
            ToneCurveGreen = new List<CurvePoint>
            {
                new(0, 20 / 255.0), new(160 / 255.0, 150 / 255.0), new(1, 1),
            },
            ToneCurveBlue = new List<CurvePoint> { new(0, 0), new(1, 204 / 255.0) },
            ToneCurveMode = ToneCurveMode.RatioPreserving,
            DisplayToneCurveLuma = new List<CurvePoint>
            {
                new(0, 0), new(128 / 255.0, 150 / 255.0), new(1, 1),
            },
            DisplayToneCurveRed = new List<CurvePoint>
            {
                new(0, 0), new(96 / 255.0, 110 / 255.0), new(1, 1),
            },
            DisplayToneCurveGreen = new List<CurvePoint>
            {
                new(0, 10 / 255.0), new(180 / 255.0, 170 / 255.0), new(1, 1),
            },
            DisplayToneCurveBlue = new List<CurvePoint> { new(0, 0), new(1, 214 / 255.0) },
            HighlightRecovery = HighlightRecoveryMode.Blend,
            AutoExposure = ToggleMode.Off,
            Look = LookMode.Neutral,
            Profile = ProfileMode.Neutral,
            LensProfileEnable = ToggleMode.Off,
            LensCorrectionDistortion = 85,
            LensCorrectionCa = 70,
            LensCorrectionVignetting = 60,
            // Imported LCP selection (#2435 / #3480): the acknowledged
            // spelling, same 64-hex digest the web and Swift suites use.
            LensProfile = "lcp1-ack:" + new string('a', 64),
            // Manual geometry (#3410) — the same seven values the Swift and
            // TypeScript canonical goldens carry, so the three suites stay
            // eyeball-comparable where the field exists on all of them.
            PerspectiveVertical = -20,
            PerspectiveHorizontal = 12.5,
            PerspectiveRotate = -3.5,
            PerspectiveScale = 110,
            PerspectiveAspect = -35,
            PerspectiveX = 8,
            PerspectiveY = -6,
            // The shared cross-language local-adjustment fixture (#358):
            // one linear and one radial layer, the same values every
            // platform's canonical-block literal pins.
            LocalAdjustments = new List<LocalAdjustment>
            {
                XmpLocalAdjustmentsTests.LinearLayer,
                XmpLocalAdjustmentsTests.RadialLayer,
            },
        };

        /// <summary>The full sidecar: <see cref="BuildAdjustments"/> plus every
        /// culling field set.</summary>
        public static XmpSidecarDocument BuildDocument() => new()
        {
            Adjustments = BuildAdjustments(),
            Rating = 4,
            Flag = "pick",
            ColorLabel = "green",
            Version = "11.0",
            ProcessVersion = "11.0",
            WbScaleVersion = 5,
        };
    }
}
