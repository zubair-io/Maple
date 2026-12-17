//! Shared `MapleAdjustmentParams` -> chain-input mapping for every
//! scene-linear FFI entry (fp16, f32, and their `_with_patches` siblings).
//!
//! Before #1486 this ~180-line slider->`AdjustmentModel` mapping was copied
//! verbatim into `scene_linear_chain.rs` and `scene_linear_chain_f32_entry.rs`.
//! Adding the two patch-compositing entries would have made four copies of a
//! block that encodes load-bearing colour contracts (#1725/#1729 WB seen-flags,
//! the #1331/#1734 non-RAW D65 delta, the #1781 WB slider frame) — so it is
//! hoisted here once and shared. This is a pure extraction: the statements and
//! their ordering are unchanged from the fp16 entry.

use super::*;
use crate::wb_frame_flat::{wb_frame_from_flat, WbFrameFlat};

/// Everything the scene-linear chain needs that is derived purely from the
/// C-ABI params. `wb_frame` is owned here so callers can hand
/// `ChainOptions::wb_frame` a borrow that outlives the options struct.
pub(crate) struct ChainInputs<'a> {
    pub model: raw_core::xmp::AdjustmentModel,
    pub decoded_temp: f32,
    pub decoded_tint: f32,
    pub primaries: raw_core::view::encode::TargetPrimaries,
    pub wb_frame: raw_core::stages::wb_camera::SliderFrameExport,
    pub noise_profile: Option<&'a [f32]>,
    pub iso: u32,
    pub whites_anchor_ev: f32,
    pub nr_sampling_scale: f32,
    pub nr_grid_origin: [i32; 2],
    /// The capture decode's creative stage (#5377), shared across ticks.
    pub creative: Option<std::sync::Arc<raw_core::pipeline::CreativeStage>>,
}

impl<'a> ChainInputs<'a> {
    /// Assemble the `ChainOptions` view over these inputs.
    pub(crate) fn options(&'a self, skip_agx: bool) -> raw_core::pipeline::ChainOptions<'a> {
        raw_core::pipeline::ChainOptions {
            decoded_temp: self.decoded_temp,
            decoded_tint: self.decoded_tint,
            wb_frame: Some(&self.wb_frame),
            skip_agx,
            target_primaries: self.primaries,
            noise_profile: self.noise_profile,
            iso: self.iso,
            nr_sampling_scale: self.nr_sampling_scale,
            nr_grid_origin: self.nr_grid_origin,
            // The per-tick buffer is the whole frame at viewport scale, so the
            // S/H detail mask anchors on the buffer itself (#2476).
            mask_long_edge: None,
            whites_anchor_ev: self
                .whites_anchor_ev
                .is_finite()
                .then_some(self.whites_anchor_ev),
            haze_map: None,
            creative: self.creative.as_deref(),
        }
    }
}

/// A stale RAW host leaves ISO 0, which keeps the legacy RAW default of 100;
/// a raster has no sensor ISO and stays unknown like the shared raster chain
/// (#4653). The CPU and GPU-live chains both resolve through this.
pub(crate) fn host_iso(iso: u32, is_raw: bool) -> u32 {
    match (iso, is_raw) {
        (0, true) => 100,
        (iso, _) => iso,
    }
}

/// # Safety
/// `p` must be a valid `MapleAdjustmentParams`; when `noise_profile_len > 0`
/// its `noise_profile_ptr` must be valid and aligned for that many `f32`s for
/// the duration of `'a`, and `creative_ptr` null or a capture decode's struct,
/// whose tables are its interned wire.
/// Fails only on creative inputs that are not a capture decode's.
pub(crate) unsafe fn chain_inputs_from_params(
    p: &MapleAdjustmentParams,
) -> Result<ChainInputs<'_>, String> {
    // Build an AdjustmentModel from the C-ABI params. Fields the chain
    // uses get copied across; sharpen + nr_color stay default (they're
    // applied on the GPU after this call returns) and other fields keep
    // the AdjustmentModel::default() values so this matches the Rust
    // pipeline's behavior on the cheap-stage subset.
    let mut model = raw_core::xmp::AdjustmentModel::default();
    if let Some(id) = raw_core::portra400::stocks::id(p.portra_400) {
        model.film_look = id.to_owned();
        model.film_strength = p.portra_strength;
        model.film_grain = p.portra_grain;
    }
    model.temperature = p.temperature;
    model.tint = p.tint;
    // FFI-supplied temperature and tint are ALWAYS explicit user state — the
    // Apple host serialises its live in-memory model and passes the values it
    // intends the pipeline to use verbatim.  Set both seen-flags to true so
    // `white_balance::resolve_wb` passes the values through unchanged.
    //
    // Without this, `resolve_wb` would fall through to its neither-seen branch
    // and compute `effective_tint = 0.0` regardless of the tint the host
    // supplied — zeroing any tint the user dialled in on every CPU refine render
    // while the GPU-live path applied it correctly, producing the horizontal
    // band visible when a refined region's WB differed from the live frame.
    // (#1725 / #1729)
    model.temperature_seen = true;
    model.tint_seen = true;
    model.exposure = p.exposure;
    model.brightness = p.brightness;
    model.contrast = p.contrast;
    model.highlights = p.highlights;
    model.shadows = p.shadows;
    model.whites = p.whites;
    model.blacks = p.blacks;
    model.vibrance = p.vibrance;
    model.saturation = p.saturation;
    model.richness = p.richness;
    model.clarity = p.clarity;
    model.texture = p.texture;
    model.nr_luminance = p.nr_luminance;
    model.dehaze = p.dehaze;
    model.vignette_amount = p.vignette_amount;
    model.vignette_feather = p.vignette_feather;
    model.grain_amount = p.grain_amount;
    model.grain_size = p.grain_size;
    model.grain_roughness = p.grain_roughness;
    model.split_tone_shadow_hue = p.split_tone_shadow_hue;
    model.split_tone_shadow_saturation = p.split_tone_shadow_saturation;
    model.split_tone_highlight_hue = p.split_tone_highlight_hue;
    model.split_tone_highlight_saturation = p.split_tone_highlight_saturation;
    model.split_tone_balance = p.split_tone_balance;
    model.wb_method = match p.wb_method {
        1 => raw_core::types::WbMethod::DiagonalRec2020,
        _ => raw_core::types::WbMethod::Cat16,
    };
    // HSL 8-band adjustments (#1112)
    model.hue_adjustment_red = p.hsl_hue_red;
    model.hue_adjustment_orange = p.hsl_hue_orange;
    model.hue_adjustment_yellow = p.hsl_hue_yellow;
    model.hue_adjustment_green = p.hsl_hue_green;
    model.hue_adjustment_aqua = p.hsl_hue_aqua;
    model.hue_adjustment_blue = p.hsl_hue_blue;
    model.hue_adjustment_purple = p.hsl_hue_purple;
    model.hue_adjustment_magenta = p.hsl_hue_magenta;
    model.saturation_adjustment_red = p.hsl_sat_red;
    model.saturation_adjustment_orange = p.hsl_sat_orange;
    model.saturation_adjustment_yellow = p.hsl_sat_yellow;
    model.saturation_adjustment_green = p.hsl_sat_green;
    model.saturation_adjustment_aqua = p.hsl_sat_aqua;
    model.saturation_adjustment_blue = p.hsl_sat_blue;
    model.saturation_adjustment_purple = p.hsl_sat_purple;
    model.saturation_adjustment_magenta = p.hsl_sat_magenta;
    model.luminance_adjustment_red = p.hsl_lum_red;
    model.luminance_adjustment_orange = p.hsl_lum_orange;
    model.luminance_adjustment_yellow = p.hsl_lum_yellow;
    model.luminance_adjustment_green = p.hsl_lum_green;
    model.luminance_adjustment_aqua = p.hsl_lum_aqua;
    model.luminance_adjustment_blue = p.hsl_lum_blue;
    model.luminance_adjustment_purple = p.hsl_lum_purple;
    model.luminance_adjustment_magenta = p.hsl_lum_magenta;
    // Black & white mix (#276) — a stale host leaves `bw_active` 0 = colour.
    model.black_white = if p.bw_active != 0.0 {
        raw_core::types::BlackWhiteMode::On
    } else {
        raw_core::types::BlackWhiteMode::Off
    };
    model.gray_mixer_red = p.bw_mix_red;
    model.gray_mixer_orange = p.bw_mix_orange;
    model.gray_mixer_yellow = p.bw_mix_yellow;
    model.gray_mixer_green = p.bw_mix_green;
    model.gray_mixer_aqua = p.bw_mix_aqua;
    model.gray_mixer_blue = p.bw_mix_blue;
    model.gray_mixer_purple = p.bw_mix_purple;
    model.gray_mixer_magenta = p.bw_mix_magenta;
    // Colour Grading (#643). These were mapped by the f32 entry but NOT by the
    // fp16 entry before this hoist — i.e. the two copies had genuinely diverged
    // and Colour Grading was inert on the fp16 CPU refine path. The shared
    // mapping takes the complete (f32) version, so both surfaces now agree.
    model.color_grade_shadow_luminance = p.color_grade_shadow_luminance;
    model.color_grade_midtone_hue = p.color_grade_midtone_hue;
    model.color_grade_midtone_saturation = p.color_grade_midtone_saturation;
    model.color_grade_midtone_luminance = p.color_grade_midtone_luminance;
    model.color_grade_highlight_luminance = p.color_grade_highlight_luminance;
    model.color_grade_global_hue = p.color_grade_global_hue;
    model.color_grade_global_saturation = p.color_grade_global_saturation;
    model.color_grade_global_luminance = p.color_grade_global_luminance;
    let (cg_blending, cg_shadow_edge, cg_highlight_edge) =
        raw_core::stages::color_grade::color_grade_zone_or_defaults(
            p.color_grade_blending,
            p.color_grade_shadow_edge,
            p.color_grade_highlight_edge,
        );
    model.color_grade_blending = cg_blending;
    model.color_grade_shadow_edge = cg_shadow_edge;
    model.color_grade_highlight_edge = cg_highlight_edge;
    model.look = raw_core::view::look::Look::from(p.look_mode);
    // Sharpen + chroma NR (#1043) — set EXPLICITLY from the params tail
    // rather than left at `AdjustmentModel::default()` (40 / 25), so a host
    // that predates the fields gets the identity short-circuit in both
    // stages instead of a surprise sharpen at 40.
    model.sharpen_amount = p.sharpen_amount;
    model.sharpen_radius = p.sharpen_radius;
    model.sharpen_detail = p.sharpen_detail;
    model.sharpen_masking = p.sharpen_masking;
    model.nr_color = p.nr_color;
    // Defringe (#3411) — see `model::defringe_triples` for the stale-tail
    // band fallback. Both amounts at 0 leaves the stage a bit-identical
    // no-op, which is what a pre-#3411 host's zero-filled tail produces.
    let (defringe_purple, defringe_green) = crate::model::defringe_triples(
        [
            p.defringe_purple_amount,
            p.defringe_purple_hue_lo,
            p.defringe_purple_hue_hi,
        ],
        [
            p.defringe_green_amount,
            p.defringe_green_hue_lo,
            p.defringe_green_hue_hi,
        ],
    );
    model.defringe_purple_amount = defringe_purple[0];
    model.defringe_purple_hue_lo = defringe_purple[1];
    model.defringe_purple_hue_hi = defringe_purple[2];
    model.defringe_green_amount = defringe_green[0];
    model.defringe_green_hue_lo = defringe_green[1];
    model.defringe_green_hue_hi = defringe_green[2];
    let (local_adjustments, mask_rasters) = read_local_adjustments(p);
    model.local_adjustments = local_adjustments;
    model.mask_rasters = mask_rasters;

    // Non-RAW WB contract (#1331 / #1734): for a non-RAW shape the uploaded
    // buffer is ALREADY at the correct linear Rec.2020 D65 white point (the
    // 8-bit JPEG/HEIF path was linearised at session open; the 16-bit pano
    // path was never WB-encoded) — there is no "as-shot" anchor to preserve,
    // only the D65 baseline. So the temp/tint sliders apply as a DELTA off
    // D65 (`decoded = 6500.0/0.0`), the SAME contract the GPU-live chain's
    // `inputs_from_params` uses when the host supplies a decoded anchor:
    // `M_net = wb(live) · wb(6500, 0)⁻¹`, identity at the default slider
    // position, shifting correctly as the user drags temp/tint.
    //
    // Earlier this branch collapsed the delta to IDENTITY outright
    // (`decoded = (p.temperature, p.tint)`, forcing `live == decoded`
    // unconditionally) — that made the temp/tint sliders permanently inert
    // on this CPU refine path regardless of the GPU-live half of the fix,
    // which is worse than the original drag-time-pop bug: a drag would shift
    // the image live on the GPU chain then SNAP BACK to unshifted on the next
    // CPU refine tick. Anchoring to D65 here instead keeps both paths
    // agreeing on the same delta at every slider position.
    //
    // Scoped to non-RAW only (`p.input_shape != 0`): RAW callers (shape 0)
    // keep the pre-existing `decoded_temperature`/`decoded_tint` passthrough
    // unchanged — the as-shot-anchored behavior legacy/headless RAW callers
    // depend on (Copilot review on #1262) is untouched by this fix.
    let (decoded_temp, decoded_tint) = if p.input_shape == 0 {
        (p.decoded_temperature, p.decoded_tint)
    } else {
        (6500.0, 0.0)
    };

    // Map the `target_primaries` u32 tag (#1337): 0 = sRGB (legacy / zero-init
    // default), 1 = Display P3.  Any other value falls back to sRGB —
    // matches the GPU-path convention (`Look::from` / `WbMethod` pattern).
    let primaries = raw_core::view::encode::TargetPrimaries::from_u32(p.target_primaries);

    // Decode the optional noise profile. `noise_profile_len == 0` or a null
    // pointer means "no profile" — pass `None` to the Rust chain so it falls
    // back to the ISO-based estimate (the pre-#1709 behaviour). When the host
    // provides a valid pointer + non-zero length, reconstruct a slice and
    // pass it through. The slice lifetime is bounded by this FFI call (the
    // host-owned buffer outlives the function call).
    let noise_profile_slice: Option<&[f32]> =
        if p.noise_profile_ptr.is_null() || p.noise_profile_len == 0 {
            None
        } else {
            // SAFETY: the caller guarantees the pointer is valid and aligned
            // for `noise_profile_len` f32 values for the duration of this call.
            Some(unsafe {
                std::slice::from_raw_parts(p.noise_profile_ptr, p.noise_profile_len as usize)
            })
        };
    let iso = host_iso(p.iso, p.skip_agx == 0);

    // WB slider frame (#1781): RAW shapes only — a non-RAW buffer has no
    // camera calibration and its D65-anchored delta stays on the generic
    // path. An absent frame (zeros) is `!is_present()` ⇒ legacy behaviour.
    let wb_frame = wb_frame_from_flat(&WbFrameFlat {
        m_cold: &p.wb_frame_m_cold,
        cct_cold: p.wb_frame_cct_cold,
        m_warm: &p.wb_frame_m_warm,
        cct_warm: p.wb_frame_cct_warm,
        scene_cct: if p.input_shape == 0 {
            p.wb_frame_scene_cct
        } else {
            0.0
        },
        as_shot_tint: p.wb_frame_as_shot_tint,
        render_cm: &p.wb_frame_render_cm,
        render_forward_matrix: &p.wb_frame_render_forward_matrix,
        render_scene_white_xyz: &p.wb_frame_render_scene_white_xyz,
        render_cm_cold: &p.wb_frame_render_cm_cold,
        render_cct_cold: p.wb_frame_render_cct_cold,
        render_cm_warm: &p.wb_frame_render_cm_warm,
        render_cct_warm: p.wb_frame_render_cct_warm,
        render_fm_cold: &p.wb_frame_render_fm_cold,
        render_fm_warm: &p.wb_frame_render_fm_warm,
        render_individual_cold: &p.wb_frame_render_individual_cold,
        render_individual_warm: &p.wb_frame_render_individual_warm,
    });
    // A capture decode's tables are its interned, process-lifetime wire.
    let creative = crate::capture_creative::creative_from_ptr::<'static>(p.creative_ptr)?;
    let model = match &creative {
        Some((header, _)) => raw_core::xmp::AdjustmentModel {
            highlight_recovery: if header.highlight_recovery {
                raw_core::xmp::HighlightRecoveryMode::OklabChromaReduction
            } else {
                raw_core::xmp::HighlightRecoveryMode::Off
            },
            ..model
        },
        None => model,
    };
    let creative = creative
        .map(|(header, tables)| crate::capture_creative::cpu_stage(&header, tables))
        .transpose()?;
    Ok(ChainInputs {
        model,
        decoded_temp,
        decoded_tint,
        primaries,
        wb_frame,
        noise_profile: noise_profile_slice,
        iso,
        whites_anchor_ev: p.whites_anchor_ev,
        nr_sampling_scale: p.nr_sampling_scale,
        nr_grid_origin: [p.nr_grid_origin_x, p.nr_grid_origin_y],
        creative,
    })
}

/// The three parametric split fields read as a group: ALL THREE exactly
/// `0.0` ⇒ absent (a zero-initialised caller, or a host that predates the
/// fields) ⇒ ACR's documented 25/50/75. Otherwise every field passes through
/// unchanged, including a genuine `0.0` in one of them — `0.0` is an
/// in-range axis position, so gating per field would make it impossible to
/// ever set a split to exactly 0 (Copilot review on #3219). Shared by the
/// GPU-live params and the curves-aware CPU chain entry (#4738).
pub(crate) fn parametric_split_or_defaults(shadow: f32, midtone: f32, highlight: f32) -> [f32; 3] {
    if shadow == 0.0 && midtone == 0.0 && highlight == 0.0 {
        [25.0, 50.0, 75.0]
    } else {
        [shadow, midtone, highlight]
    }
}
