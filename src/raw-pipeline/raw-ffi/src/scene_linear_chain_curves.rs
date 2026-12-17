//! Curves-aware fused per-tick entry (#2576).
//!
//! `MapleAdjustmentParams` is a scalars-only ABI — user point tone curves
//! (variable-length knot lists) cannot ride it, so hosts whose CPU fallback
//! renders through `maple_apply_chain_and_encode_display_f32` had no way to
//! preview a point-curve edit (the GPU live path takes knot pointers in
//! `MapleGpuLiveParams`; the develop path parses them from the sidecar).
//! This sibling entry keeps the params struct untouched (no ABI break for
//! existing hosts) and takes the four per-channel knot lists alongside it,
//! injecting them into the SAME model the scalar entry builds — the curve
//! therefore applies at its canonical stage position, identical to the
//! develop path, not as a post-hoc approximation.
//!
//! A null / empty `curves` pointer makes this entry behave exactly like
//! `maple_apply_chain_and_encode_display_f32`.
//!
//! `MapleToneCurves` also carries the display-referred `display_*` curves
//! (#2232, `crs:ToneCurvePV2012*`) — Windows' `RenderEngine.RenderTick` is
//! this entry's one production caller and has no GPU live session, so this
//! CPU fused entry is where its per-tick chain picks up the new stage.
//! Appended at the struct tail per the offset-stable ABI convention.

use crate::error::set_last_error;
use crate::scene_linear_chain::chain_inputs_from_params;
use crate::scene_linear_chain::{maple_encode_display_richness_f32, MapleAdjustmentParams};
use raw_core::types::{ToneCurve, ToneCurveMode};

/// User point tone curves for the curves-aware chain entry. Each pointer is
/// a flat `[x0, y0, x1, y1, ...]` f32 list; `len` counts FLOATS (2× points),
/// matching `MapleGpuLiveParams`' tone-curve fields. Null/zero-length lists
/// are the identity for that channel.
#[repr(C)]
pub struct MapleToneCurves {
    pub luma_ptr: *const f32,
    pub luma_len: usize,
    pub red_ptr: *const f32,
    pub red_len: usize,
    pub green_ptr: *const f32,
    pub green_len: usize,
    pub blue_ptr: *const f32,
    pub blue_len: usize,
    /// 0 = PerChannel, 1 = RatioPreserving.
    pub mode: u32,
    // --- display-referred (post-AgX) tone curves (#2232) —
    //     `crs:ToneCurvePV2012*`. Same flat `(x, y)` pair wire shape as the
    //     scene-linear fields above. Appended at the struct tail per the
    //     offset-stable ABI convention: a stale host leaves every pointer
    //     null / len 0 ⇒ identity curves ⇒ the pass is a no-op, bit-identical
    //     to pre-#2232 output. ---
    pub display_luma_ptr: *const f32,
    pub display_luma_len: usize,
    pub display_red_ptr: *const f32,
    pub display_red_len: usize,
    pub display_green_ptr: *const f32,
    pub display_green_len: usize,
    pub display_blue_ptr: *const f32,
    pub display_blue_len: usize,
    // --- #4738: the parametric tone curve (`tone_curves` stage input) that
    //     the scalar params never carried. Regions are the four ACR-style
    //     sliders in `[-100, 100]`; splits are axis positions in `[0, 100]`
    //     read as a trio — all three `0.0` ⇒ the 25/50/75 defaults (see
    //     `parametric_split_or_defaults`). Zero-initialised ⇒ identity. ---
    pub parametric_highlights: f32,
    pub parametric_lights: f32,
    pub parametric_darks: f32,
    pub parametric_shadows: f32,
    pub parametric_shadow_split: f32,
    pub parametric_midtone_split: f32,
    pub parametric_highlight_split: f32,
    // --- #5041: Oklab secondary color curves (Stage 22b). Same flat `(x, y)`
    //     pair wire shape as `luma_ptr` above. Null/zero-length = identity. ---
    pub color_curve_hue_vs_hue_ptr: *const f32,
    pub color_curve_hue_vs_hue_len: usize,
    pub color_curve_hue_vs_sat_ptr: *const f32,
    pub color_curve_hue_vs_sat_len: usize,
    pub color_curve_hue_vs_luma_ptr: *const f32,
    pub color_curve_hue_vs_luma_len: usize,
    pub color_curve_luma_vs_sat_ptr: *const f32,
    pub color_curve_luma_vs_sat_len: usize,
    pub color_curve_sat_vs_sat_ptr: *const f32,
    pub color_curve_sat_vs_sat_len: usize,
    pub color_curve_sat_vs_luma_ptr: *const f32,
    pub color_curve_sat_vs_luma_len: usize,
}

/// # Safety
/// `ptr` must be valid for `len` f32 reads, or null. A trailing odd float
/// (len not a multiple of 2) is ignored rather than read as a half-pair.
/// Everything `MapleToneCurves` carries that the scalar params ABI cannot:
/// point curves, their mode, the display-referred curves (#2232) and the
/// parametric regions + splits (#4738). Shared by every curves-aware entry.
///
/// # Safety
/// Each non-null `*_ptr` must point at `*_len` readable `f32`s.
pub(crate) unsafe fn inject_tone_curves(
    model: &mut raw_core::xmp::AdjustmentModel,
    c: &MapleToneCurves,
) {
    model.tone_curve_luma = curve_from_flat(c.luma_ptr, c.luma_len);
    model.tone_curve_red = curve_from_flat(c.red_ptr, c.red_len);
    model.tone_curve_green = curve_from_flat(c.green_ptr, c.green_len);
    model.tone_curve_blue = curve_from_flat(c.blue_ptr, c.blue_len);
    model.tone_curve_mode = match c.mode {
        1 => ToneCurveMode::RatioPreserving,
        _ => ToneCurveMode::PerChannel,
    };
    model.display_tone_curve_luma = curve_from_flat(c.display_luma_ptr, c.display_luma_len);
    model.display_tone_curve_red = curve_from_flat(c.display_red_ptr, c.display_red_len);
    model.display_tone_curve_green = curve_from_flat(c.display_green_ptr, c.display_green_len);
    model.display_tone_curve_blue = curve_from_flat(c.display_blue_ptr, c.display_blue_len);
    model.parametric_highlights = c.parametric_highlights;
    model.parametric_lights = c.parametric_lights;
    model.parametric_darks = c.parametric_darks;
    model.parametric_shadows = c.parametric_shadows;
    let [shadow, midtone, highlight] = crate::scene_linear_chain::parametric_split_or_defaults(
        c.parametric_shadow_split,
        c.parametric_midtone_split,
        c.parametric_highlight_split,
    );
    model.parametric_shadow_split = shadow;
    model.parametric_midtone_split = midtone;
    model.parametric_highlight_split = highlight;
    model.color_curve_hue_vs_hue =
        curve_from_flat(c.color_curve_hue_vs_hue_ptr, c.color_curve_hue_vs_hue_len);
    model.color_curve_hue_vs_sat =
        curve_from_flat(c.color_curve_hue_vs_sat_ptr, c.color_curve_hue_vs_sat_len);
    model.color_curve_hue_vs_luma =
        curve_from_flat(c.color_curve_hue_vs_luma_ptr, c.color_curve_hue_vs_luma_len);
    model.color_curve_luma_vs_sat =
        curve_from_flat(c.color_curve_luma_vs_sat_ptr, c.color_curve_luma_vs_sat_len);
    model.color_curve_sat_vs_sat =
        curve_from_flat(c.color_curve_sat_vs_sat_ptr, c.color_curve_sat_vs_sat_len);
    model.color_curve_sat_vs_luma =
        curve_from_flat(c.color_curve_sat_vs_luma_ptr, c.color_curve_sat_vs_luma_len);
}

unsafe fn curve_from_flat(ptr: *const f32, len: usize) -> ToneCurve {
    if ptr.is_null() || len < 2 {
        return ToneCurve::default();
    }
    let flat = std::slice::from_raw_parts(ptr, len);
    ToneCurve::new(flat.chunks_exact(2).map(|c| (c[0], c[1])).collect())
}

/// Curves-aware sibling of `maple_apply_chain_and_encode_display_f32`:
/// scene-linear chain then display encode over one f32 RGBA buffer, with the
/// user point tone curves applied at their canonical chain stage. Buffer
/// contract, error codes, and aliasing rules match the scalar fused entry.
///
/// # Safety
/// Pointer contracts as for the scalar entry; additionally `curves` (when
/// non-null) must point to a valid `MapleToneCurves` whose lists satisfy
/// [`curve_from_flat`]'s contract for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn maple_apply_chain_and_encode_display_curves_f32(
    in_ptr: *const f32,
    width: u32,
    height: u32,
    params: *const MapleAdjustmentParams,
    curves: *const MapleToneCurves,
    out_ptr: *mut f32,
) -> i32 {
    crate::error::catch_panic_rc("maple_apply_chain_and_encode_display_curves_f32", || {
        chain_with_film(
            in_ptr,
            width,
            height,
            params,
            curves,
            None,
            0.0,
            out_ptr,
            None,
            std::ptr::null(),
        )
    })
}

/// Film-aware sibling for a cached LUT; no LUT decoding/copying per tick.
/// # Safety
/// Same buffer contracts as the curves entry. `film` must be null or a live
/// `maple_film_lut_create` handle retained until this call returns.
#[no_mangle]
pub unsafe extern "C" fn maple_apply_chain_and_encode_display_curves_film_f32(
    in_ptr: *const f32,
    width: u32,
    height: u32,
    params: *const MapleAdjustmentParams,
    curves: *const MapleToneCurves,
    film: *const crate::film::MapleFilmLut,
    strength: f32,
    out_ptr: *mut f32,
) -> i32 {
    crate::error::catch_panic_rc(
        "maple_apply_chain_and_encode_display_curves_film_f32",
        || {
            if !strength.is_finite() || !(0.0..=100.0).contains(&strength) {
                set_last_error("film chain: strength must be finite and in 0..100".into());
                return 4;
            }
            chain_with_film(
                in_ptr,
                width,
                height,
                params,
                curves,
                film.as_ref().map(|handle| &handle.lut),
                strength,
                out_ptr,
                None,
                std::ptr::null(),
            )
        },
    )
}

#[repr(C)]
pub struct MapleChainWindow {
    pub x: u32,
    pub y: u32,
    pub full_width: u32,
    pub full_height: u32,
}

impl From<&MapleChainWindow> for raw_core::pipeline::ChainWindow {
    fn from(window: &MapleChainWindow) -> Self {
        Self {
            x: window.x,
            y: window.y,
            full_width: window.full_width,
            full_height: window.full_height,
        }
    }
}

/// # Safety
/// Same lifetime and buffer contract as the Film entry; window must be valid
/// and `haze` null or a live `MapleHazeMap` — the frame's dehaze maps from
/// `maple_scene_linear_chain_haze_map_f32`, required (else `8`) when dehaze is
/// engaged globally or in a layer (#3287).
#[no_mangle]
pub unsafe extern "C" fn maple_apply_chain_and_encode_window_f32(
    in_ptr: *const f32,
    width: u32,
    height: u32,
    params: *const MapleAdjustmentParams,
    curves: *const MapleToneCurves,
    film: *const crate::film::MapleFilmLut,
    strength: f32,
    window: *const MapleChainWindow,
    haze: *const crate::MapleHazeMap,
    out_ptr: *mut f32,
) -> i32 {
    crate::error::catch_panic_rc("maple_apply_chain_and_encode_window_f32", || {
        let Some(window) = window.as_ref() else {
            set_last_error("native detail: null window".into());
            return 1;
        };
        if !strength.is_finite() || !(0.0..=100.0).contains(&strength) {
            set_last_error("native detail: invalid film strength".into());
            return 4;
        }
        chain_with_film(
            in_ptr,
            width,
            height,
            params,
            curves,
            film.as_ref().map(|f| &f.lut),
            strength,
            out_ptr,
            Some(window.into()),
            haze,
        )
    })
}

unsafe fn chain_with_film(
    in_ptr: *const f32,
    width: u32,
    height: u32,
    params: *const MapleAdjustmentParams,
    curves: *const MapleToneCurves,
    film: Option<&raw_core::film::FilmLut>,
    strength: f32,
    out_ptr: *mut f32,
    window: Option<raw_core::pipeline::ChainWindow>,
    haze: *const crate::MapleHazeMap,
) -> i32 {
    if in_ptr.is_null() || params.is_null() || out_ptr.is_null() {
        set_last_error("apply_chain_and_encode_display_curves_f32: null pointer".into());
        return 1;
    }
    if width == 0 || height == 0 {
        set_last_error(format!(
            "apply_chain_and_encode_display_curves_f32: zero dimension width={} height={}",
            width, height
        ));
        return 2;
    }
    let lanes = match (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
    {
        Some(n) => n,
        None => {
            set_last_error(format!(
                "apply_chain_and_encode_display_curves_f32: pixel-count overflow width={} height={}",
                width, height
            ));
            return 3;
        }
    };
    let p = &*params;

    // Same shared slider -> model mapping as every chain entry (#1486), then
    // inject the point curves the scalar ABI cannot carry.
    let mut ci = match chain_inputs_from_params(p) {
        Ok(ci) => ci,
        Err(e) => {
            set_last_error(e);
            return 8;
        }
    };
    // The separate strength argument belongs to the cached LUT. Both the
    // curves-only and tiled callers can pass zero when a simulation is active.
    if film.is_some() && ci.model.film_look.is_empty() {
        ci.model.film_strength = strength;
    }
    if !curves.is_null() {
        inject_tone_curves(&mut ci.model, &*curves);
    }
    let opts = raw_core::pipeline::ChainOptions {
        haze_map: haze.as_ref().map(|haze| &*haze.0),
        ..ci.options(p.skip_agx != 0)
    };

    let in_slice = std::slice::from_raw_parts(in_ptr, lanes);
    let rendered = match window {
        Some(window) => raw_core::pipeline::apply_scene_linear_chain_f32_windowed(
            in_slice, width, height, &ci.model, &opts, film, window,
        ),
        None => raw_core::pipeline::apply_scene_linear_chain_f32_with_film(
            in_slice, width, height, &ci.model, &opts, film,
        ),
    };
    let out_vec = match rendered {
        Ok(v) => v,
        Err(e) => {
            set_last_error(format!("apply_chain_and_encode_display_curves_f32: {}", e));
            return 8;
        }
    };
    if out_vec.len() != lanes {
        set_last_error(format!(
            "apply_chain_and_encode_display_curves_f32: chain returned {} lanes, expected {}",
            out_vec.len(),
            lanes
        ));
        return 9;
    }

    maple_encode_display_richness_f32(out_vec.as_ptr(), width, height, 0, p.richness, out_ptr)
}
