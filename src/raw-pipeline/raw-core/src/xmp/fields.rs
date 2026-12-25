//! Attribute → `AdjustmentModel` field mapping for the XMP walker.
//!
//! Split out of `xmp/mod.rs` in #365: the nested-element tone-curve path
//! pushed that file past the 600-line hard budget, and this `match` — one arm
//! per sidecar attribute, ~70 of them — is the part that grows on its own
//! schedule every time a slider ships. The contents are a pure move; the
//! walker in `mod.rs` still owns document structure and precedence state.

use super::{
    AdjustmentModel, AutoExposureMode, AutoLateralCa, DemosaicChoice, HighlightRecoveryMode,
    HotPixelSuppressionMode, LensProfileEnable, Look, Profile, ToneCurveMode, WbMethod, WbSource,
};
use crate::error::{Error, Result};

pub(super) fn set_field(
    m: &mut AdjustmentModel,
    key: &str,
    value: &str,
    sigma_seen: &mut bool,
    profile_seen: &mut bool,
    has_crop: bool,
) -> Result<()> {
    let v = || {
        let parsed = value.parse::<f32>().map_err(|e| {
            Error::Xmp(format!(
                "field {} has non-numeric value {}: {}",
                key, value, e
            ))
        })?;
        // Reject non-finite values (#1943). `f32::from_str` happily accepts
        // "NaN", "inf", "-infinity", etc., and there is no other finite-value
        // scrub on model fields — the only one in the pipeline
        // (`pipeline::finite_or_zero`) runs per-pixel on rendered RGB at the
        // very end, so a non-finite slider from a hand-edited or corrupted
        // sidecar would otherwise propagate through exposure/WB/tone math for a
        // whole render before being silently zeroed pixel-by-pixel (a black or
        // garbled frame with no surfaced error). Treat a non-finite numeric
        // attribute the same as a non-numeric one: fail the parse loudly.
        if !parsed.is_finite() {
            return Err(Error::Xmp(format!(
                "field {} has non-finite value {}",
                key, value
            )));
        }
        Ok(parsed)
    };
    match key {
        "crs:Temperature" => {
            m.temperature = v()?;
            m.temperature_seen = true;
        }
        "crs:Tint" => {
            m.tint = v()?;
            m.tint_seen = true;
        }
        "crs:Exposure2012" => m.exposure = v()?,
        // Brightness midtone-band gain (#1102, tone/zoom design § 4.1).
        // Maple-proprietary `papp:` key — deliberately NOT `crs:Brightness`,
        // which is ACR process-version-2010 (default +50, removed in PV2012)
        // with different semantics; reusing it would corrupt Lightroom
        // interop. Absent attribute → default 0 (stage no-op).
        "papp:Brightness" => m.brightness = v()?,
        "crs:Contrast2012" => m.contrast = v()?,
        "crs:Highlights2012" => m.highlights = v()?,
        "crs:Shadows2012" => m.shadows = v()?,
        "crs:Whites2012" => m.whites = v()?,
        "crs:Blacks2012" => m.blacks = v()?,
        // Parametric tone-curve region sliders (PV2012 four-region model;
        // prerequisite for #368). These map onto the four parametric region
        // scalars consumed by `stages::tone_curves::parametric`.
        "crs:ParametricHighlights" => m.parametric_highlights = v()?,
        "crs:ParametricLights" => m.parametric_lights = v()?,
        "crs:ParametricDarks" => m.parametric_darks = v()?,
        "crs:ParametricShadows" => m.parametric_shadows = v()?,
        // ACR's parametric split-point keys (defaults 25/50/75, #2320).
        // The curve builder does not yet consume these fields (#3152) —
        // they are round-tripped here so a Lightroom/ACR sidecar with
        // moved split points no longer silently loses them on save.
        "crs:ParametricShadowSplit" => m.parametric_shadow_split = v()?,
        "crs:ParametricMidtoneSplit" => m.parametric_midtone_split = v()?,
        "crs:ParametricHighlightSplit" => m.parametric_highlight_split = v()?,
        // Manual geometry (#3410) — Adobe's `crs:Perspective*` seven. Read
        // unrescaled, so a Lightroom-authored keystone lands on the slider
        // at the number Lightroom wrote.
        "crs:PerspectiveVertical" => m.perspective_vertical = v()?,
        "crs:PerspectiveHorizontal" => m.perspective_horizontal = v()?,
        "crs:PerspectiveRotate" => m.perspective_rotate = v()?,
        "crs:PerspectiveScale" => m.perspective_scale = v()?,
        "crs:PerspectiveAspect" => m.perspective_aspect = v()?,
        "crs:PerspectiveX" => m.perspective_x = v()?,
        "crs:PerspectiveY" => m.perspective_y = v()?,
        "crs:Vibrance" => m.vibrance = v()?,
        "crs:Saturation" => m.saturation = v()?,
        "papp:Richness" => m.richness = v()?,
        "crs:Clarity2012" => m.clarity = v()?,
        "crs:Texture" => m.texture = v()?,
        "crs:Sharpness" => m.sharpen_amount = v()?,
        "crs:SharpenRadius" => m.sharpen_radius = v()?,
        "crs:SharpenDetail" => m.sharpen_detail = v()?,
        "crs:SharpenEdgeMasking" => m.sharpen_masking = v()?,
        // Capture sharpening (Richardson-Lucy deconvolution) — Maple-proprietary,
        // distinct from the reference renderer's `crs:Sharpness` unsharp-mask
        // sliders above. Lives under the `papp:` namespace because the
        // reference renderer has no equivalent control.
        //
        // #456: PR #452 swapped the integer-radius tripled-box-blur PSF for a
        // true Gaussian parameterised by float sigma but kept the XMP key as
        // `papp:CaptureSharpeningRadius`. We rename to
        // `papp:CaptureSharpeningSigma` here and keep a read-only back-compat
        // path for the legacy key. `Sigma` always wins over `Radius` (even if
        // `Radius` appears second in document order); the legacy value is
        // not rescaled — the field's interpretation changed but no shipping
        // sidecar carries a non-zero value, so a rescale would be a guess.
        "papp:CaptureSharpeningAmount" => m.capture_sharpening_amount = v()?,
        "papp:CaptureSharpeningSigma" => {
            m.capture_sharpening_sigma = v()?;
            *sigma_seen = true;
        }
        "papp:CaptureSharpeningRadius" => {
            if !*sigma_seen {
                m.capture_sharpening_sigma = v()?;
            }
        }
        "crs:LuminanceSmoothing" => m.nr_luminance = v()?,
        "crs:ColorNoiseReduction" => m.nr_color = v()?,
        // Decode-time chroma pre-filter (#1104, tone/zoom design § 3.1).
        // Maple-proprietary `papp:` key — there is no ACR equivalent (ACR's
        // ColorNoiseReduction maps onto the late-chain `nr_color` NLM
        // above; this one runs inside the decode product). Absent attribute
        // → default 0 (stage is a bit-identical skip).
        "papp:ChromaPrefilter" => m.chroma_prefilter = v()?,
        // BM3D deep denoise (#1105, tone/zoom design § 3.2). Maple-
        // proprietary `papp:` key; input-referred decode-product stage.
        // Absent attribute → default 0 (bit-identical skip).
        "papp:DeepDenoise" => m.deep_denoise = v()?,
        "crs:Dehaze" => m.dehaze = v()?,
        // S5 effects fields (ticket #643). Lightroom-compatible `crs:` keys
        // so sidecars interchange with Lightroom for these tools. Pipeline
        // math is a follow-up; the parser just stores the user's values so
        // they round-trip across sessions. `grain_roughness` is mapped to
        // LR's `crs:GrainFrequency` (Maple's naming follows the S5 spec).
        "crs:PostCropVignetteAmount" => m.vignette_amount = v()?,
        "crs:PostCropVignetteFeather" => m.vignette_feather = v()?,
        "crs:GrainAmount" => m.grain_amount = v()?,
        "crs:GrainSize" => m.grain_size = v()?,
        "crs:GrainFrequency" => m.grain_roughness = v()?,
        // Film emulation look (epic #2683, film design 2026-08-06).
        // Maple-proprietary `papp:` keys — no ACR equivalent (`FilmLook` is
        // a catalog id, not a numeric slider). Absent attribute -> default
        // ("" / 100), stage no-op. An id the catalog doesn't recognise is
        // accepted here rather than rejected: it resolves as identity at
        // render time (see `raw_core::film`), so a sidecar authored against
        // a newer catalog still opens instead of failing the whole parse.
        "papp:FilmLook" => m.film_look = value.to_string(),
        "papp:FilmStrength" => m.film_strength = v()?,
        "papp:FilmGrain" => m.film_grain = v()?,
        "crs:SplitToningShadowHue" => m.split_tone_shadow_hue = v()?,
        "crs:SplitToningShadowSaturation" => m.split_tone_shadow_saturation = v()?,
        "crs:SplitToningHighlightHue" => m.split_tone_highlight_hue = v()?,
        "crs:SplitToningHighlightSaturation" => m.split_tone_highlight_saturation = v()?,
        "crs:SplitToningBalance" => m.split_tone_balance = v()?,
        // Colour grading (#275). ACR's Color Grading panel writes the
        // shadow/highlight hue+sat and the balance to the `crs:SplitToning*`
        // keys above and namespaces the rest under `crs:ColorGrade*`; Maple
        // follows that layout exactly so sidecars interchange both ways.
        "crs:ColorGradeShadowLum" => m.color_grade_shadow_luminance = v()?,
        "crs:ColorGradeMidtoneHue" => m.color_grade_midtone_hue = v()?,
        "crs:ColorGradeMidtoneSat" => m.color_grade_midtone_saturation = v()?,
        "crs:ColorGradeMidtoneLum" => m.color_grade_midtone_luminance = v()?,
        "crs:ColorGradeHighlightLum" => m.color_grade_highlight_luminance = v()?,
        "crs:ColorGradeGlobalHue" => m.color_grade_global_hue = v()?,
        "crs:ColorGradeGlobalSat" => m.color_grade_global_saturation = v()?,
        "crs:ColorGradeGlobalLum" => m.color_grade_global_luminance = v()?,
        // Zone-isolation controls (#5040): Maple-proprietary `papp:ColorGrade*`
        // keys (deliberately ignoring `crs:ColorGradeBlending` so Lightroom
        // sidecars do not alter Maple's zone weights).
        "papp:ColorGradeBlending" => m.color_grade_blending = v()?,
        "papp:ColorGradeShadowEdge" => m.color_grade_shadow_edge = v()?,
        "papp:ColorGradeHighlightEdge" => m.color_grade_highlight_edge = v()?,
        // HSL 8-band (#1112, tone/zoom design § 10.4). ACR/Lightroom-compatible
        // `crs:` keys for direct sidecar interchange. Band order: Red, Orange,
        // Yellow, Green, Aqua, Blue, Purple, Magenta.
        "crs:HueAdjustmentRed" => m.hue_adjustment_red = v()?,
        "crs:HueAdjustmentOrange" => m.hue_adjustment_orange = v()?,
        "crs:HueAdjustmentYellow" => m.hue_adjustment_yellow = v()?,
        "crs:HueAdjustmentGreen" => m.hue_adjustment_green = v()?,
        "crs:HueAdjustmentAqua" => m.hue_adjustment_aqua = v()?,
        "crs:HueAdjustmentBlue" => m.hue_adjustment_blue = v()?,
        "crs:HueAdjustmentPurple" => m.hue_adjustment_purple = v()?,
        "crs:HueAdjustmentMagenta" => m.hue_adjustment_magenta = v()?,
        "crs:SaturationAdjustmentRed" => m.saturation_adjustment_red = v()?,
        "crs:SaturationAdjustmentOrange" => m.saturation_adjustment_orange = v()?,
        "crs:SaturationAdjustmentYellow" => m.saturation_adjustment_yellow = v()?,
        "crs:SaturationAdjustmentGreen" => m.saturation_adjustment_green = v()?,
        "crs:SaturationAdjustmentAqua" => m.saturation_adjustment_aqua = v()?,
        "crs:SaturationAdjustmentBlue" => m.saturation_adjustment_blue = v()?,
        "crs:SaturationAdjustmentPurple" => m.saturation_adjustment_purple = v()?,
        "crs:SaturationAdjustmentMagenta" => m.saturation_adjustment_magenta = v()?,
        "crs:LuminanceAdjustmentRed" => m.luminance_adjustment_red = v()?,
        "crs:LuminanceAdjustmentOrange" => m.luminance_adjustment_orange = v()?,
        "crs:LuminanceAdjustmentYellow" => m.luminance_adjustment_yellow = v()?,
        "crs:LuminanceAdjustmentGreen" => m.luminance_adjustment_green = v()?,
        "crs:LuminanceAdjustmentAqua" => m.luminance_adjustment_aqua = v()?,
        "crs:LuminanceAdjustmentBlue" => m.luminance_adjustment_blue = v()?,
        "crs:LuminanceAdjustmentPurple" => m.luminance_adjustment_purple = v()?,
        "crs:LuminanceAdjustmentMagenta" => m.luminance_adjustment_magenta = v()?,
        "crs:WhiteBalance" => {
            m.unresolved_auto_wb = value == "Auto";
            if let Some((temp, tint)) =
                crate::types::adjustment::WhiteBalancePreset::from_name(value)
                    .and_then(|preset| preset.pair())
            {
                m.temperature = temp;
                m.tint = tint;
            }
            // Auto without numbers is resolved after RAW decode (#4669).
            // As Shot, Custom and unknown names retain the numeric defaults.
        }
        // Local adjustments (ticket #280). Slice 1's wire format — compact
        // JSON in a single attribute — is superseded by the canonical
        // `crs:GradientBasedCorrections` / `crs:CircularGradientBasedCorrections`
        // nested-RDF form (#358, `xmp/local_adjustments/`). This arm is now
        // migration-only: a sidecar still carrying the legacy attribute (a
        // hand-authored pre-#358 fixture; no writer emits it anymore) still
        // loads, but `super::parse` overwrites `model.local_adjustments` with
        // whatever the canonical-form walker collected whenever that walker
        // found at least one layer — see the precedence note there.
        "papp:LocalAdjustments" => {
            m.local_adjustments = crate::types::local_adjustment::decode_local_adjustments(value)
                .map_err(|e| Error::Xmp(format!("LocalAdjustments: {e}")))?;
        }
        // Baked AI removals (#1486). Compact-JSON array of removal metadata
        // (region + patch_ref + bake snapshot); patch pixels live out-of-band in
        // `.maple/inpaint/`. Tolerant reader — unknown element kinds skip, only a
        // corrupt removal still fails the parse. A record refused only by a
        // check added in #3933 is not applied but never fails the parse:
        // whether it should is an open owner decision (#3936).
        "papp:InpaintRemovals" => {
            let decoded = crate::types::inpaint::decode_removals_tolerant(value);
            if let Some(cause) = decoded
                .refused
                .iter()
                .find(|cause| cause.was_refused_before_3933())
            {
                return Err(Error::Xmp(format!("InpaintRemovals: {cause}")));
            }
            for cause in &decoded.refused {
                eprintln!("[raw-core] xmp: papp:InpaintRemovals: removal not applied: {cause}");
            }
            m.inpaint_removals = decoded.removals;
        }
        "papp:HighlightRecoveryMode" => {
            m.highlight_recovery = match value {
                "off" | "Off" => HighlightRecoveryMode::Off,
                "blend" | "Blend" => HighlightRecoveryMode::Blend,
                "luminance" | "Luminance" => HighlightRecoveryMode::Luminance,
                "chromaticadaptation" | "ChromaticAdaptation" => {
                    HighlightRecoveryMode::ChromaticAdaptation
                }
                // Ticket #471: post-DCP Oklab chroma reduction (opt-in).
                "oklabchromareduction" | "OklabChromaReduction" => {
                    HighlightRecoveryMode::OklabChromaReduction
                }
                other => {
                    return Err(Error::Xmp(format!(
                        "unknown HighlightRecoveryMode: {}",
                        other
                    )))
                }
            };
        }
        // DisplayLookCurve (ticket #371; retired in #443 — Wave-3 closing
        // step of #416). The field is a no-op at the pipeline level
        // post-#443; this branch is kept so pre-#443 sidecars carrying
        // `papp:Look` parse cleanly into the model. Absent attribute ->
        // default (`Look::Default`).
        //
        // Auto Profile (#536): `papp:Look` ALSO migrates into the new
        // `papp:Profile` field — `Default`/`Auto` → `Profile::Auto`,
        // `Neutral` → `Profile::Neutral`. Migration is gated on
        // `!*profile_seen` so a `papp:Profile` attribute on the same
        // element always wins, regardless of document order.
        "papp:Look" => {
            m.look = match value {
                "neutral" | "Neutral" => Look::Neutral,
                "default" | "Default" => Look::Default,
                other => return Err(Error::Xmp(format!("unknown Look: {}", other))),
            };
            if !*profile_seen {
                if value.eq_ignore_ascii_case("Default") || value.eq_ignore_ascii_case("Auto") {
                    m.profile = Profile::Auto;
                } else if value.eq_ignore_ascii_case("Neutral") {
                    m.profile = Profile::Neutral;
                }
                // Unknown legacy values — already rejected by the Look match
                // above, so the migration arm is unreachable for them.
            }
        }
        // Render-shaping profile (Auto Profile Phase 1, #536). New
        // canonical attribute that replaces `papp:Look` migration above.
        // Absent attribute → default (`Profile::Auto`). Setting
        // `profile_seen` blocks the legacy migration from clobbering this
        // value if `papp:Look` appears later in the same attribute set.
        "papp:Profile" => {
            *profile_seen = true;
            m.profile = match value {
                v if v.eq_ignore_ascii_case("Auto") => Profile::Auto,
                v if v.eq_ignore_ascii_case("Neutral") => Profile::Neutral,
                // Legacy `AcrMatch` (#1722, retired in #2312): the chart-fitted
                // view transform was superseded by Auto's per-image
                // embedded-JPEG fit, which targets the same reference without
                // the over-exposure on real bodies. Sidecars written by
                // `maple-cli --profile acr-match` (or by hand) migrate to
                // `Auto` rather than failing the whole parse — same philosophy
                // as the `papp:Look` migration above. Deliberately a specific
                // arm, not a catch-all: unknown values still error.
                v if v.eq_ignore_ascii_case("AcrMatch") => Profile::Auto,
                other => return Err(Error::Xmp(format!("unknown Profile: {}", other))),
            };
        }
        // User white-balance method (ticket #431). Absent attribute ->
        // default (`Cat16`) — proper chromatic adaptation. Pre-#431
        // sidecars (which never carried this attribute) implicitly
        // upgrade to CAT16, which is acceptable: the tint convention
        // changes sign vs the legacy diagonal-gain path, but #431 is
        // the documented switchover; users who need the old behaviour
        // opt in via `papp:WbMethod="DiagonalRec2020"`.
        // White-balance provenance (#2434). Deliberately NOT strict, unlike
        // every other `papp:` enum here: those change how the image renders,
        // so a value this build cannot honour is a real reason to refuse the
        // sidecar rather than silently develop it wrong. `wb_source` renders
        // nothing — it is a label on where the pair came from. Hard-failing
        // it would mean a sidecar written by a future build that adds a
        // source loses EVERY adjustment on open, to protect a caption. So an
        // unrecognised value falls back to the default, matching what the
        // Swift and TS parsers do (#3309). The sample point and
        // algorithm version are plain numerics.
        "papp:WbSource" => {
            m.wb_source = match value {
                "Auto" | "auto" => WbSource::Auto,
                "Preset" | "preset" => WbSource::Preset,
                "Sampled" | "sampled" => WbSource::Sampled,
                "Manual" | "manual" => WbSource::Manual,
                _ => WbSource::AsShot,
            };
        }
        "papp:WbSampleX" => m.wb_sample_x = v()?,
        "papp:WbSampleY" => m.wb_sample_y = v()?,
        "papp:WbAlgorithmVersion" => m.wb_algorithm_version = v()?,
        "papp:WbMethod" => {
            m.wb_method = match value {
                "cat16" | "Cat16" | "CAT16" => WbMethod::Cat16,
                "diagonalrec2020" | "DiagonalRec2020" => WbMethod::DiagonalRec2020,
                other => return Err(Error::Xmp(format!("unknown WbMethod: {}", other))),
            };
        }
        // Per-image auto-exposure mode (ticket #429). Absent attribute ->
        // default (`On`) — scene mid-gray anchored to 0.18 before AgX.
        // Existing sidecars produced before #429 don't carry
        // `papp:AutoExposure`; they pick up the new default, which is the
        // point of the PR — every camera lands at the same AgX position
        // unless the user opts out per-image with `papp:AutoExposure="Off"`.
        "papp:AutoExposure" => {
            m.auto_exposure = match value {
                "on" | "On" => AutoExposureMode::On,
                "off" | "Off" => AutoExposureMode::Off,
                other => return Err(Error::Xmp(format!("unknown AutoExposure: {}", other))),
            };
        }
        // Hot/dead-pixel suppression (#1106). Absent attribute -> default
        // (`Off` — bit-identical decode). Pre-demosaic defect replacement;
        // users opt in per-image.
        "papp:HotPixelSuppression" => {
            m.hot_pixel_suppression = match value {
                "on" | "On" => HotPixelSuppressionMode::On,
                "off" | "Off" => HotPixelSuppressionMode::Off,
                other => {
                    return Err(Error::Xmp(format!(
                        "unknown HotPixelSuppression: {}",
                        other
                    )))
                }
            };
        }
        // Bayer demosaic kernel override (#3413). Absent attribute ->
        // default (`Auto`, the noise-adaptive selection). Adobe has no
        // equivalent key, so this lives in the `papp:` namespace.
        "papp:Demosaic" => {
            m.demosaic = match value {
                "auto" | "Auto" => DemosaicChoice::Auto,
                "amaze" | "Amaze" | "AMaZE" => DemosaicChoice::Amaze,
                "rcd" | "Rcd" | "RCD" => DemosaicChoice::Rcd,
                "dualamaze" | "DualAmaze" => DemosaicChoice::DualAmaze,
                "dualrcd" | "DualRcd" => DemosaicChoice::DualRcd,
                "lmmse" | "Lmmse" | "LMMSE" => DemosaicChoice::Lmmse,
                other => return Err(Error::Xmp(format!("unknown Demosaic: {}", other))),
            };
        }
        // Tone-curve application mode (ticket #436). Absent attribute ->
        // default (`PerChannel`) — pre-#436 behavior. Existing sidecars
        // round-trip unchanged. Users opt into ratio/hue-preservation via
        // `papp:ToneCurveMode="RatioPreserving"`.
        "papp:ToneCurveMode" => {
            m.tone_curve_mode = match value {
                "perchannel" | "PerChannel" => ToneCurveMode::PerChannel,
                "ratiopreserving" | "RatioPreserving" => ToneCurveMode::RatioPreserving,
                other => return Err(Error::Xmp(format!("unknown ToneCurveMode: {}", other))),
            };
        }
        // Crop / straighten — spec § 01 / § 3.12 (ticket #277).
        // crs:Crop{Top,Left,Bottom,Right} are gated by crs:HasCrop
        // (false/absent → ignore). crs:CropAngle is always parsed — it
        // can appear without the rect for a pure straighten (spec § 01
        // invariant 3). crs:HasCrop and crs:CropConstrainToWarp are
        // consumed / accepted but not stored on the model.
        "crs:CropTop" if has_crop => m.crop.top = v()?,
        "crs:CropLeft" if has_crop => m.crop.left = v()?,
        "crs:CropBottom" if has_crop => m.crop.bottom = v()?,
        "crs:CropRight" if has_crop => m.crop.right = v()?,
        "crs:CropAngle" => m.crop.angle = v()?,
        // DNG-embedded lens corrections (#376). ACR/Lightroom-compatible
        // `crs:` keys so sidecars interchange. Absent attributes → defaults
        // (enabled, all three at 100), which is exactly ACR's behaviour for a
        // DNG that carries a profile and a no-op for one that does not.
        "crs:LensProfileEnable" => {
            m.lens_profile_enable = match super::parse_xmp_bool(value) {
                Some(true) => LensProfileEnable::On,
                Some(false) => LensProfileEnable::Off,
                None => return Err(Error::Xmp(format!("unknown LensProfileEnable: {}", value))),
            };
        }
        "crs:LensProfileDistortionScale" => m.lens_correction_distortion = v()?,
        "crs:LensProfileChromaticAberrationScale" => m.lens_correction_ca = v()?,
        "crs:LensProfileVignettingScale" => m.lens_correction_vignetting = v()?,
        // Profile-free lens corrections (#3411). `crs:AutoLateralCA` is
        // ACR's "Remove Chromatic Aberration" checkbox, written with the
        // same "1"/"0" spelling as `crs:LensProfileEnable` above; the six
        // `crs:Defringe*` keys are ACR's Defringe amounts + hue bands.
        // Absent attributes → defaults (off, ACR's 30/70 and 40/60 bands).
        "crs:AutoLateralCA" => {
            m.auto_lateral_ca = match super::parse_xmp_bool(value) {
                Some(true) => AutoLateralCa::On,
                Some(false) => AutoLateralCa::Off,
                None => return Err(Error::Xmp(format!("unknown AutoLateralCA: {}", value))),
            };
        }
        "crs:DefringePurpleAmount" => m.defringe_purple_amount = v()?,
        "crs:DefringePurpleHueLo" => m.defringe_purple_hue_lo = v()?,
        "crs:DefringePurpleHueHi" => m.defringe_purple_hue_hi = v()?,
        "crs:DefringeGreenAmount" => m.defringe_green_amount = v()?,
        "crs:DefringeGreenHueLo" => m.defringe_green_hue_lo = v()?,
        "crs:DefringeGreenHueHi" => m.defringe_green_hue_hi = v()?,
        "papp:LensProfile" => {
            if !value.is_empty() {
                crate::lens_profile::parse_reference(value).map_err(Error::Xmp)?;
            }
            m.lens_profile = value.to_owned();
        }
        "crs:HasCrop" => {}              // consumed in the pre-pass
        "crs:CropConstrainToWarp" => {}  // ACR compat — no Maple semantics
        "papp:WbScaleVersion" => {}      // consumed at document level in `parse` (#1780)
        "papp:RetouchFrameVersion" => {} // consumed at document level in `parse` (#4473)
        "papp:LensFrameVersion" => {}    // consumed at document level in `parse` (#6836)
        // Black & white mix (#276) — ACR-compatible `crs:ConvertToGrayscale`
        // + `crs:GrayMixer*`, handled in the sibling module (600-LOC budget).
        _ => {
            if let Some(result) = super::black_white::set_field(key, value, v, m) {
                return result;
            }
            // Slices 1-2-3-4 ignore everything else.
        }
    }
    Ok(())
}
