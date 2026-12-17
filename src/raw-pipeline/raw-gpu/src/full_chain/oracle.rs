//! Shared test-support harness for the composed-chain parity gates (epic #925,
//! P4a / P4b). Extracted from `full_chain/tests.rs` so the LIVE-chain gate
//! (`live_chain/tests.rs`, P4b / #1027) drives the SAME CPU oracle, `Case`
//! builder, and scene-linear fixture rather than a copy that could drift.
//!
//! Declared once (`pub(crate) mod oracle` in `full_chain.rs`, test+native only)
//! and reached by both test files through `crate::full_chain::oracle::*`. Holds
//! NO `#[test]` fns — only the fixtures and the CPU reference both gates share:
//!
//! - [`scene_linear_rgba`] — the structured scene-linear Rec.2020 RGBA fixture
//!   (the kind the post-DCP develop chain produces).
//! - [`Case`] — the one-source-of-truth `AdjustmentModel` + per-image data; both
//!   the GPU [`FullChainInputs`] and the CPU oracle derive from it.
//! - [`cpu_oracle`] — runs the SAME stages in develop order via the real
//!   `raw-core` stage fns, INCLUDING each stage's no-op short-circuit (the
//!   `apply` fns early-return at default values). This is what makes the LIVE
//!   gate honest: a neutral `Case` → `cpu_oracle` runs only the view tail (every
//!   scene-linear `apply` short-circuits), so the gated `build_live_chain` (which
//!   OMITS those passes) must match it, while the ungated `build_full_chain_passes`
//!   (which runs them unconditionally) diverges. See `live_chain/tests.rs`.
//! - [`nonidentity_curve`] / [`nonidentity_lut`] / [`identity_curve`] /
//!   [`identity_lut`] — Auto Profile curve + residual LUT fixtures (non-identity
//!   for the loaded cases; identity for the pure-neutral gating case so the only
//!   surviving passes are genuinely unavoidable).
//! - [`max_abs_diff`] / [`moved`] — the diff metrics both gates report.

use crate::capture_sharpening::CaptureSharpeningParams;
use crate::color_curves::ColorCurveInputs;
use crate::display_tone_curve::DisplayToneCurveInputs;
use crate::tone_curves::{CurveMode, ToneCurveInputs};
use crate::FullChainInputs;

use raw_core::film::FilmLut;
use raw_core::image::{ColorSpace, Image};
use raw_core::types::{BlackWhiteMode, ToneCurveMode, WbMethod};
use raw_core::view::auto_profile::apply::apply_curve;
use raw_core::view::auto_profile::curve::{ChannelCurve, ProfileCurve};
use raw_core::view::auto_profile::lut::ColorLut;
use raw_core::xmp::AdjustmentModel;

/// A scene-linear Rec.2020 RGBA test buffer (the kind the post-DCP develop chain
/// produces). Spans the full working range every stage cares about:
///   - shadow / midtone / highlight greys (tone, curve, NR),
///   - saturated primaries (Oklab vibrance/saturation, WB channel coupling, the
///     AgX hue-restoring sigmoid + the display-encode gamut compression),
///   - HDR scene-headroom values > 1 (AgX sigmoid + compress_input soft-knee),
///   - a slightly-negative channel (clamp paths),
///   - spatial neighbours that differ from their surround (so the guided-filter /
///     dehaze / sharpen / NLM kernels are non-vacuous — a flat field is a
///     near-fixed-point for every spatial stage).
///
/// 8×8 = 64 pixels so the 15×15 dehaze window and radius-20 clarity box-blur
/// have a meaningful interior + border (smaller and the shrinking-window border
/// policy dominates; this keeps both regions exercised).
pub fn scene_linear_rgba(w: usize, h: usize) -> Vec<f32> {
    let mut v = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            // A deterministic, structured field: smooth gradients with a few
            // sharp local features so spatial kernels see real edges.
            let t = i as f32 / (w * h) as f32; // 0..1 ramp
            let edge = if (x + y) % 5 == 0 { 0.6 } else { 0.0 }; // periodic edges
            let r = (0.05 + t * 1.3 + edge).max(-0.02);
            let g = 0.04 + (1.0 - t) * 0.9 + 0.5 * ((x as f32 * 0.7).sin().abs());
            let b = 0.03 + t * 0.5 + 0.4 * ((y as f32 * 0.9).cos().abs());
            // Seed a couple of saturated primaries + an HDR value explicitly.
            let (r, g, b) = match i % 11 {
                0 => (0.80, 0.10, 0.10), // saturated red
                3 => (0.10, 0.80, 0.10), // saturated green
                5 => (0.10, 0.10, 0.80), // saturated blue
                7 => (5.00, 3.00, 1.50), // HDR scene-headroom
                _ => (r, g, b),
            };
            v.extend_from_slice(&[r, g, b, 1.0]);
        }
    }
    v
}

/// Derive the same 3×3 WB matrix raw-core's `apply` uses, single-sourced from
/// raw-core (`wb_cat16_matrix` / `wb_gains`) — so the GPU `WhiteBalancePass`
/// matmul is pinned to the CPU stage.
pub fn wb_matrix(temperature: f32, tint: f32, method: WbMethod) -> [[f32; 3]; 3] {
    match method {
        WbMethod::Cat16 => raw_core::stages::white_balance::wb_cat16_matrix(temperature, tint).0,
        WbMethod::DiagonalRec2020 => {
            let g = raw_core::stages::white_balance::wb_gains(temperature, tint);
            [[g[0], 0.0, 0.0], [0.0, g[1], 0.0], [0.0, 0.0, g[2]]]
        }
    }
}

/// Bridge a raw-gpu `CaptureSharpeningParams` to its raw-core twin (field-for-
/// field; same names) so the CPU oracle calls the real stage with matching args.
pub fn rc_capture(
    p: &CaptureSharpeningParams,
) -> raw_core::stages::capture_sharpening::CaptureSharpeningParams {
    raw_core::stages::capture_sharpening::CaptureSharpeningParams {
        sigma: p.sigma,
        iterations: p.iterations,
        highlight_threshold: p.highlight_threshold,
        strength: p.strength,
        noise_floor: p.noise_floor,
    }
}

/// Shared per-image ISO for both composed-chain implementations.
pub const CASE_ISO: u32 = 100;

/// The one-source-of-truth case: an `AdjustmentModel` + per-image data. The GPU
/// [`FullChainInputs`] (via [`Case::gpu_inputs`]) AND the CPU oracle (via
/// [`cpu_oracle`]) both derive from this, so the two sides can never disagree on
/// *what* each stage does — only on the float arithmetic the parity gate bounds.
pub struct Case {
    pub model: AdjustmentModel,
    pub capture: Option<CaptureSharpeningParams>,
    pub curve: Option<ProfileCurve>,
    pub lut: ColorLut,
    /// WB method (the model carries temp/tint; method is a separate enum field).
    pub wb_method: WbMethod,
    /// A loaded film-look LUT (epic #2683, Task 7) — display-linear, runs
    /// between `color_grade` and `grain`. `None` (the value every existing
    /// case uses) means no look is loaded: [`Case::gpu_inputs`] emits
    /// `film_lut_size: 0`, so [`build_split`]/`build_live_split` omit
    /// `FilmLutPass` entirely and [`cpu_oracle`] skips the `film_look::apply`
    /// call — both sides stay exactly as they were before this field existed.
    pub film_lut: Option<FilmLut>,
    /// Film-look blend strength, 0..100 nominal. Only meaningful when
    /// `film_lut` is `Some`.
    pub film_strength: f32,
}

impl Case {
    /// Bind the same full-frame pre-edit statistic used by the CPU oracle.
    pub fn gpu_inputs_for(&self, input: &[f32]) -> FullChainInputs<'static> {
        FullChainInputs {
            nr_sampling_scale: 1.0,
            nr_grid_origin: [0, 0],
            whites_anchor_ev: frame_whites_anchor(input),
            ..self.gpu_inputs()
        }
    }

    /// Structural-test inputs; numeric tests must use `gpu_inputs_for` to
    /// capture the actual frame statistic.
    /// Assemble the GPU-side [`FullChainInputs`] from this case's model + per-
    /// image data — the GPU stage params come straight from the CPU model.
    pub fn gpu_inputs(&self) -> FullChainInputs<'static> {
        FullChainInputs {
            nr_sampling_scale: 1.0,
            nr_grid_origin: [0, 0],
            wb_matrix: wb_matrix(self.model.temperature, self.model.tint, self.wb_method),
            wb_temperature: self.model.temperature,
            wb_tint: self.model.tint,
            whites_anchor_ev: 0.0,
            tone: [
                self.model.exposure,
                self.model.brightness,
                self.model.highlights,
                self.model.shadows,
                self.model.whites,
                self.model.blacks,
            ],
            tone_curves: ToneCurveInputs {
                parametric: [
                    self.model.parametric_shadows,
                    self.model.parametric_darks,
                    self.model.parametric_lights,
                    self.model.parametric_highlights,
                ],
                parametric_split: [
                    self.model.parametric_shadow_split,
                    self.model.parametric_midtone_split,
                    self.model.parametric_highlight_split,
                ],
                luma: self.model.tone_curve_luma.points.clone(),
                red: self.model.tone_curve_red.points.clone(),
                green: self.model.tone_curve_green.points.clone(),
                blue: self.model.tone_curve_blue.points.clone(),
                mode: match self.model.tone_curve_mode {
                    ToneCurveMode::PerChannel => CurveMode::PerChannel,
                    ToneCurveMode::RatioPreserving => CurveMode::RatioPreserving,
                },
            },
            vibrance: self.model.vibrance,
            saturation: self.model.saturation,
            richness: self.model.richness,
            hsl_hue: [
                self.model.hue_adjustment_red,
                self.model.hue_adjustment_orange,
                self.model.hue_adjustment_yellow,
                self.model.hue_adjustment_green,
                self.model.hue_adjustment_aqua,
                self.model.hue_adjustment_blue,
                self.model.hue_adjustment_purple,
                self.model.hue_adjustment_magenta,
            ],
            hsl_sat: [
                self.model.saturation_adjustment_red,
                self.model.saturation_adjustment_orange,
                self.model.saturation_adjustment_yellow,
                self.model.saturation_adjustment_green,
                self.model.saturation_adjustment_aqua,
                self.model.saturation_adjustment_blue,
                self.model.saturation_adjustment_purple,
                self.model.saturation_adjustment_magenta,
            ],
            hsl_lum: [
                self.model.luminance_adjustment_red,
                self.model.luminance_adjustment_orange,
                self.model.luminance_adjustment_yellow,
                self.model.luminance_adjustment_green,
                self.model.luminance_adjustment_aqua,
                self.model.luminance_adjustment_blue,
                self.model.luminance_adjustment_purple,
                self.model.luminance_adjustment_magenta,
            ],
            bw_mix: [
                self.model.gray_mixer_red,
                self.model.gray_mixer_orange,
                self.model.gray_mixer_yellow,
                self.model.gray_mixer_green,
                self.model.gray_mixer_aqua,
                self.model.gray_mixer_blue,
                self.model.gray_mixer_purple,
                self.model.gray_mixer_magenta,
            ],
            bw_active: self.model.black_white == BlackWhiteMode::On,
            clarity: self.model.clarity,
            texture: self.model.texture,
            dehaze: self.model.dehaze,
            mask_orientation: 1,
            defringe: raw_core::stages::defringe::params_from_model(&self.model)
                .map(|p| crate::DefringeInputs {
                    all_hues_strength: p.all_hues_strength,
                    purple_strength: p.purple_strength,
                    purple_lo: p.purple_lo,
                    purple_hi: p.purple_hi,
                    green_strength: p.green_strength,
                    green_lo: p.green_lo,
                    green_hi: p.green_hi,
                })
                .unwrap_or_default(),
            local_adjustments: raw_core::types::layers_to_flat(&self.model.local_adjustments),
            // Every existing `Case` leaves `model.mask_rasters` empty (#3271)
            // — bitmap-mask parity is covered directly by
            // `local_adjustments/tests.rs`'s own dedicated gate, not this
            // shared whole-chain oracle.
            mask_rasters: Vec::new(),
            // Scope-pass parity (#3272) is covered by `scope/tests.rs` and
            // `live_session/tests_scope.rs`, not this oracle — every `Case`
            // leaves it disabled.
            scope: crate::ScopeRequest::default(),
            vignette_amount: self.model.vignette_amount,
            vignette_feather: self.model.vignette_feather,
            grain_amount: self.model.grain_amount,
            grain_size: self.model.grain_size,
            grain_roughness: self.model.grain_roughness,
            split_tone_shadow_hue: self.model.split_tone_shadow_hue,
            split_tone_shadow_saturation: self.model.split_tone_shadow_saturation,
            split_tone_highlight_hue: self.model.split_tone_highlight_hue,
            split_tone_highlight_saturation: self.model.split_tone_highlight_saturation,
            split_tone_balance: self.model.split_tone_balance,
            color_grade_shadow_luminance: self.model.color_grade_shadow_luminance,
            color_grade_midtone_hue: self.model.color_grade_midtone_hue,
            color_grade_midtone_saturation: self.model.color_grade_midtone_saturation,
            color_grade_midtone_luminance: self.model.color_grade_midtone_luminance,
            color_grade_highlight_luminance: self.model.color_grade_highlight_luminance,
            color_grade_global_hue: self.model.color_grade_global_hue,
            color_grade_global_saturation: self.model.color_grade_global_saturation,
            color_grade_global_luminance: self.model.color_grade_global_luminance,
            color_grade_blending: self.model.color_grade_blending,
            color_grade_shadow_edge: self.model.color_grade_shadow_edge,
            color_grade_highlight_edge: self.model.color_grade_highlight_edge,
            sharpen_amount: self.model.sharpen_amount,
            sharpen_radius: self.model.sharpen_radius,
            sharpen_detail: self.model.sharpen_detail,
            sharpen_masking: self.model.sharpen_masking,
            nr_luminance: self.model.nr_luminance,
            nr_color: self.model.nr_color,
            contrast: self.model.contrast,
            capture_sharpening: self.capture,
            profile_curve_flat: self
                .curve
                .as_ref()
                .map(ProfileCurve::to_flat)
                .unwrap_or_default()
                .into(),
            residual_lut_size: self.lut.size,
            residual_lut_data: self.lut.data.clone().into(),
            // sRGB primaries — oracle always uses the default (#1337).
            target_primaries: 0,
            // All oracle cases are RAW — the full chain.
            input_shape: crate::full_chain::InputShape::PostDcpRec2020Fp16,
            // The absent profile and known ISO match the CPU oracle. Both sides
            // exercise the existing ISO fallback rather than comparing different
            // per-image metadata. Explicit profile rows are covered separately.
            noise_profile: Vec::new(),
            iso: CASE_ISO,
            // Off by default (`film_lut: None`) — omits `FilmLutPass`.
            film_strength: self.film_strength,
            portra: raw_core::portra400::Settings::from_model(&self.model).map(|stock| {
                crate::PortraView {
                    table: raw_core::portra400::stocks::table(stock.code),
                    strength: stock.strength,
                    grain_gain: stock.gain(),
                }
            }),
            film_lut_size: self.film_lut.as_ref().map_or(0, |l| l.size as u32),
            film_lut_key: if self.film_lut.is_some() { 1 } else { 0 },
            film_lut_data: self
                .film_lut
                .as_ref()
                .map(|l| l.data.clone())
                .unwrap_or_default()
                .into(),
            display_tone_curves: DisplayToneCurveInputs {
                master: self.model.display_tone_curve_luma.points.clone(),
                red: self.model.display_tone_curve_red.points.clone(),
                green: self.model.display_tone_curve_green.points.clone(),
                blue: self.model.display_tone_curve_blue.points.clone(),
            },
            color_curves: ColorCurveInputs {
                hue_vs_hue: self.model.color_curve_hue_vs_hue.points.clone().into(),
                hue_vs_sat: self.model.color_curve_hue_vs_sat.points.clone().into(),
                hue_vs_luma: self.model.color_curve_hue_vs_luma.points.clone().into(),
                luma_vs_sat: self.model.color_curve_luma_vs_sat.points.clone().into(),
                sat_vs_sat: self.model.color_curve_sat_vs_sat.points.clone().into(),
                sat_vs_luma: self.model.color_curve_sat_vs_luma.points.clone().into(),
            },
            creative: None,
        }
    }
}

pub fn frame_whites_anchor(input: &[f32]) -> f32 {
    raw_core::view::whites_anchor::measure(input.len() / 4, |i| {
        [input[i * 4], input[i * 4 + 1], input[i * 4 + 2]]
    })
}

/// The scene-linear stages in develop order UP TO (but not including) dehaze —
/// the exact buffer `raw_core::stages::dehaze::apply` measures its atmospheric
/// light from. Each `apply` short-circuits at its own no-op threshold, which is
/// what the gated `build_live_chain`'s pass-inclusion `if`s replicate.
fn pre_dehaze_image(input: &[f32], w: u32, h: u32, case: &Case) -> Image {
    let mut img = Image::new(w, h, ColorSpace::SceneLinearRec2020);
    img.whites_anchor_ev = Some(frame_whites_anchor(input));
    for (i, chunk) in input.chunks_exact(4).enumerate() {
        img.pixels[i] = [chunk[0], chunk[1], chunk[2]];
    }
    if let Some(p) = &case.capture {
        raw_core::stages::capture_sharpening::apply_capture_sharpening(&mut img, &rc_capture(p));
    }
    raw_core::stages::white_balance::apply(
        &mut img,
        case.model.temperature,
        case.model.tint,
        case.wb_method,
    );
    raw_core::stages::scene_tone_controls::apply(&mut img, &case.model);
    raw_core::stages::tone_curves::apply(&mut img, &case.model);
    raw_core::stages::vibrance::apply(&mut img, case.model.vibrance);
    raw_core::stages::saturation::apply(&mut img, case.model.saturation);
    // HSL (#1112) — after saturation, before clarity (develop order, scene-linear).
    raw_core::stages::hsl::apply_model(&mut img, &case.model);
    raw_core::stages::color_curves::apply_model(&mut img, &case.model);
    raw_core::stages::clarity::apply(&mut img, case.model.clarity);
    raw_core::stages::texture::apply(&mut img, case.model.texture);
    img
}

/// [`pre_dehaze_image`] as an interleaved RGBA f32 buffer (alpha = 1.0) — the
/// shape [`crate::compute_airlight`] takes. (#3602)
pub fn cpu_oracle_pre_dehaze(input: &[f32], w: u32, h: u32, case: &Case) -> Vec<f32> {
    let img = pre_dehaze_image(input, w, h, case);
    let mut out = Vec::with_capacity(input.len());
    for p in &img.pixels {
        out.extend_from_slice(&[p[0], p[1], p[2], 1.0]);
    }
    out
}

/// The ONE atmospheric light a chain-output parity gate must hand to BOTH sides
/// (#3602). Dehaze measures A from its own input buffer, so the GPU chain and
/// this CPU oracle each measure it from a buffer that agrees with the other only
/// to the chains' float tolerance (~5e-6 absolute, measured on Metal). That is
/// harmless on a photograph, whose dark channel has structure — but on a
/// synthetic fixture whose dark channel is flatter than that tolerance,
/// `atmospheric_light`'s exact top-0.1% rank cut ranks pure float noise and the
/// two sides select different pixels, moving A by ~6% and the presented bytes by
/// ~60/255. Gates that compare GPU bytes against this oracle therefore pin A
/// here, on the CPU oracle's own pre-dehaze buffer, and feed it to the GPU chain
/// as `AirlightSource::Cpu`. Zero when dehaze is inactive (A is then unused).
pub fn shared_airlight(input: &[f32], w: u32, h: u32, case: &Case) -> [f32; 3] {
    if case.model.dehaze.abs() < 1e-3 {
        return [0.0; 3];
    }
    let pre = cpu_oracle_pre_dehaze(input, w, h, case);
    crate::compute_airlight(&pre, w as usize, h as usize)
}

/// The CPU reference: run the SAME stages in the SAME order by calling the real
/// `raw-core` stage functions on an `Image`, then the full view tail (incl.
/// `srgb_gamma_encode` in its render position). Returns a flat interleaved RGBA
/// buffer (alpha = 1.0).
///
/// CRUCIAL for the LIVE gate: every scene-linear `apply` fn here short-circuits
/// at its no-op threshold (e.g. `vibrance::apply` returns early at `|v| < 1e-3`),
/// so a neutral `Case` yields the same pixels the *gated* `build_live_chain`
/// produces (which OMITS those passes) — but NOT what the *ungated*
/// `build_full_chain_passes` produces (which runs them unconditionally). That
/// gap is exactly what `live_chain/tests.rs` measures.
pub fn cpu_oracle(input: &[f32], w: u32, h: u32, case: &Case) -> Vec<f32> {
    let mut img = pre_dehaze_image(input, w, h, case);
    raw_core::stages::dehaze::apply(&mut img, case.model.dehaze);
    // Defringe (#3411) — develop's 12a slot, between dehaze and local
    // adjustments. Both amounts default to 0, so every pre-#3411 case
    // short-circuits here exactly as `build_split` omits the pass.
    raw_core::stages::defringe::apply_model(&mut img, &case.model);
    // Local adjustments (#1698) — develop's 12b slot, between dehaze and
    // vignette. Empty for every existing case, so the shared oracle stays
    // bit-identical for them.
    raw_core::stages::local_adjustments::apply(
        &mut img,
        &case.model.local_adjustments,
        &case.model.mask_rasters,
    );
    raw_core::stages::vignette::apply(
        &mut img,
        case.model.vignette_amount,
        case.model.vignette_feather,
    );
    raw_core::stages::sharpen::apply(
        &mut img,
        case.model.sharpen_amount,
        case.model.sharpen_radius,
        case.model.sharpen_detail,
        case.model.sharpen_masking,
    );
    raw_core::stages::noise_reduction::apply_luminance(
        &mut img,
        case.model.nr_luminance,
        None,
        CASE_ISO,
    );
    raw_core::stages::noise_reduction::apply_color(&mut img, case.model.nr_color, None, CASE_ISO);

    // --- view tail (agx → rec2020_to_srgb → srgb_gamma_encode → curve → LUT,
    //     matching the GPU suffix AND raw-core's render tail exactly). ALWAYS
    //     runs on both sides — even a neutral image must go through the view
    //     transform to become a display image. ---
    raw_core::view::agx::apply_with_film(&mut img, &case.model, None);
    // Display-referred point curves (#2232) — post-AgX, before color_grade,
    // matching the GPU suffix's `DisplayToneCurvePass` position exactly.
    raw_core::stages::display_tone_curve::apply(&mut img, &case.model);
    raw_core::stages::color_grade::apply_model(&mut img, &case.model);
    // Film look (epic #2683, Task 7) — display-linear, between color_grade
    // and grain (raw-core's `render` position; see `stages::film_look`'s
    // module docs). Skipped entirely when no look is loaded, mirroring
    // `build_split`'s `film_lut_size > 0` presence gate exactly.
    if let Some(lut) = &case.film_lut {
        raw_core::stages::film_look::apply(&mut img, lut, case.film_strength);
    }
    raw_core::stages::grain::apply(
        &mut img,
        case.model.grain_amount,
        case.model.grain_size,
        case.model.grain_roughness,
    );
    raw_core::view::encode::rec2020_to_srgb(&mut img);
    raw_core::view::encode::srgb_gamma_encode(&mut img);
    // Buffer is now DisplayEncodedSrgb in [0,1]. apply_curve / ColorLut operate on
    // an interleaved RGB f32 slice; run them on the same domain the GPU passes do.
    let mut rgb: Vec<f32> = Vec::with_capacity(img.pixels.len() * 3);
    for p in &img.pixels {
        rgb.extend_from_slice(&[p[0], p[1], p[2]]);
    }
    if let Some(curve) = &case.curve {
        apply_curve(&mut rgb, curve);
    }
    case.lut.apply(&mut rgb);

    // Repack to RGBA (alpha 1.0) to match the GPU readback shape.
    let mut out = Vec::with_capacity(input.len());
    for px in rgb.chunks_exact(3) {
        let [r, g, b] =
            raw_core::view::richness::apply_pixel([px[0], px[1], px[2]], case.model.richness);
        out.extend_from_slice(&[r, g, b, 1.0]);
    }
    out
}

/// A non-identity Auto Profile curve: real per-channel gamma curves + a small
/// cross-channel matrix tweak, so the curve Pass's matrix + per-channel paths
/// both run (an identity-only curve would leave that path vacuous).
pub fn nonidentity_curve() -> ProfileCurve {
    let gamma = |g: f32| {
        let mut c = ChannelCurve::identity();
        for a in c.anchors.iter_mut() {
            a.1 = a.0.powf(g);
        }
        c
    };
    let mut c = ProfileCurve::identity();
    c.r = gamma(0.9);
    c.g = gamma(1.05);
    c.b = gamma(0.95);
    // A small off-diagonal cross-channel mix (keeps it near-identity but
    // non-trivial so the matrix matmul is exercised).
    c.matrix = [[0.98, 0.01, 0.01], [0.01, 0.98, 0.01], [0.01, 0.01, 0.98]];
    c
}

/// A non-identity residual LUT: the identity grid warped by a mild per-node
/// gamma so the trilinear lookup carries a real residual (not a pass-through).
pub fn nonidentity_lut(size: usize) -> ColorLut {
    let mut lut = ColorLut::identity(size);
    for v in lut.data.iter_mut() {
        *v = v.clamp(0.0, 1.0).powf(0.92);
    }
    lut
}

/// The identity Auto Profile curve — for the PURE-neutral gating case, where the
/// only surviving passes must be genuinely unavoidable (the view tail). The
/// curve pass still runs (view tail always runs) but is a near-identity, so it
/// can't mask a gating bug by accidentally moving pixels.
pub fn identity_curve() -> ProfileCurve {
    ProfileCurve::identity()
}

/// The identity residual LUT — the neutral-case sibling of [`identity_curve`].
pub fn identity_lut(size: usize) -> ColorLut {
    ColorLut::identity(size)
}

/// A deterministic pseudo-random `size`³ film-look LUT (xorshift32, no `rand`
/// dep) — a real `.mlut`-shaped, NON-identity grid so a composed-chain case
/// that loads one exercises the tetrahedral interpolation off the identity
/// diagonal, not a passthrough. Mirrors `film_lut/tests.rs`'s own
/// `random_film_lut` helper (duplicated rather than shared across the two
/// `#[cfg(test)]` module trees, which don't see each other's private items).
pub fn random_film_lut(size: usize, seed: u32) -> FilmLut {
    let mut state = seed | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state as f32) * (1.0 / 4_294_967_295.0)
    };
    let data: Vec<f32> = (0..(size * size * size * 3)).map(|_| next()).collect();
    FilmLut { size, data }
}

/// Max absolute per-element difference between two equal-length buffers.
pub fn max_abs_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len(), "buffer length mismatch");
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f32, f32::max)
}

/// How much a chain moved the image vs the raw input (sanity floor: a gate that
/// passes only because nothing happened is vacuous).
pub fn moved(input: &[f32], out: &[f32]) -> f32 {
    max_abs_diff(input, out)
}
