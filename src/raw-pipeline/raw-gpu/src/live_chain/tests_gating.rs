//! Input-shape + sub-parameter pass-inclusion gates for the LIVE chain
//! (epic #925, P4b-core / #1027) — split out of `live_chain/tests.rs` to keep
//! each file under the 600-LOC budget (mirrors `gpu_render`'s `tests` /
//! `tests_sizing` split). Same `crate::full_chain::oracle` harness as the
//! sibling `tests` module; reuses its `pub(super)` helpers
//! (`neutral_case` / `run_live_chain` / `TEST_SESSION_ID`).
//!
//! These are the *pass-inclusion* corners of the gate, distinct from the
//! sibling file's core neutral/single-stage/split parity gates:
//!   - the RAW-vs-non-RAW input-shape view-tail skip (#1331 / #1513 / #1516),
//!     proven both structurally (pass count) and at the pixel (AgX crush), and
//!   - the sub-parameter short-circuits (#1109 / #1110 / #1111): a stage's
//!     shape/hue/feather sub-slider alone must NOT engage its pass.

use super::tests::{neutral_case, run_live_chain, LIVE_CHAIN_BUDGET, TEST_SESSION_ID};
use super::*;
use crate::dehaze::AirlightSource;
use crate::full_chain::oracle::{frame_whites_anchor, max_abs_diff};
use raw_core::image::{ColorSpace, Image};

/// #1513/#1516 PIXEL PROOF (real GPU): a WHITE scene-linear pixel is AgX-crushed
/// to ~0.76 gamma for a RAW shape but passes ~unchanged (1.0 = 255) for a NON-RAW
/// shape (look stages skipped) — proving the gate's pixel effect, not just the list.
#[test]
fn nonraw_white_survives_agx_but_raw_white_is_crushed() {
    let (w, h) = (8usize, 8usize);
    let input: Vec<f32> = std::iter::repeat([1.0f32, 1.0, 1.0, 1.0])
        .take(w * h)
        .flatten()
        .collect();
    let case = neutral_case();

    let mut raw_inputs = case.gpu_inputs();
    raw_inputs.input_shape = crate::full_chain::InputShape::PostDcpRec2020Fp16;
    let raw_white = run_live_chain(&input, w as u32, h as u32, &raw_inputs)[0];

    let mut nonraw_inputs = case.gpu_inputs();
    nonraw_inputs.input_shape = crate::full_chain::InputShape::LinearRec2020Fp16;
    let nonraw_white = run_live_chain(&input, w as u32, h as u32, &nonraw_inputs)[0];

    assert!(
        raw_white < 0.9,
        "RAW white must be AgX-compressed (<0.9 gamma); got {raw_white}"
    );
    assert!(
        nonraw_white > 0.999,
        "NON-RAW white must stay 1.0 (=255), not crushed by AgX/look stages (#1513/#1516); got {nonraw_white}"
    );
}

/// ABSENT AUTO ARTIFACTS (Neutral / unavailable-Auto): the RAW live chain skips
/// each look stage independently, matching raw-core's `if let Some` skips. The
/// stages ride inside the sRGB gamma pass (#6242), so the tail stays three
/// passes either way and presence shows up in the pool signature instead. A
/// PRESENT identity curve/LUT still runs (raw-core applies a present curve too).
#[test]
fn raw_shape_keeps_one_tail_pass_whatever_look_is_fitted() {
    let no_airlight = AirlightSource::Cpu([0.0; 3]);
    let case = neutral_case();
    let present = case.gpu_inputs();
    assert_eq!(
        build_live_chain(&present, no_airlight.clone()).len(),
        VIEW_TAIL_PASS_COUNT,
        "present (identity) artifacts must keep the full tail"
    );
    let mut absent = case.gpu_inputs();
    absent.profile_curve_flat = Vec::new().into();
    absent.residual_lut_size = 0;
    absent.residual_lut_data = Vec::new().into();
    assert_eq!(
        build_live_chain(&absent, no_airlight.clone()).len(),
        VIEW_TAIL_PASS_COUNT,
        "absent artifacts leave plain sRGB gamma in the look's slot"
    );
    let mut no_curve = case.gpu_inputs();
    no_curve.profile_curve_flat = Vec::new().into();
    assert_eq!(
        build_live_chain(&no_curve, no_airlight.clone()).len(),
        VIEW_TAIL_PASS_COUNT,
        "an absent curve must not change the tail's pass count"
    );
    let mut no_lut = case.gpu_inputs();
    no_lut.residual_lut_size = 0;
    no_lut.residual_lut_data = Vec::new().into();
    assert_eq!(
        build_live_chain(&no_lut, no_airlight.clone()).len(),
        VIEW_TAIL_PASS_COUNT,
        "an absent LUT must not change the tail's pass count"
    );
    // The pool must see the shape change: absent vs present hash apart.
    assert_ne!(
        chain_signature(&present, (8, 8), TEST_SESSION_ID),
        chain_signature(&absent, (8, 8), TEST_SESSION_ID),
        "look presence must land in a fresh pool bucket"
    );
}

/// CPU reference for a neutral model with NO Auto artifacts: every scene-linear
/// stage short-circuits (neutral_case), the tail runs AgX → encode → gamma, and
/// curve+LUT are SKIPPED — raw-core's `detail.rs` / `auto_fit.rs` `if let Some`
/// path. (`cpu_oracle` always applies its case's curve+LUT, so it can't express
/// absence; this replicates its neutral tail minus the look.)
fn cpu_tail_without_look(input: &[f32], w: u32, h: u32) -> Vec<f32> {
    let mut img = Image::new(w, h, ColorSpace::SceneLinearRec2020);
    img.whites_anchor_ev = Some(frame_whites_anchor(input));
    for (i, chunk) in input.chunks_exact(4).enumerate() {
        img.pixels[i] = [chunk[0], chunk[1], chunk[2]];
    }
    raw_core::view::agx::apply(&mut img, 0.0, 0.0);
    raw_core::view::encode::rec2020_to_srgb(&mut img);
    raw_core::view::encode::srgb_gamma_encode(&mut img);
    let mut out = Vec::with_capacity(input.len());
    for p in &img.pixels {
        out.extend_from_slice(&[p[0], p[1], p[2], 1.0]);
    }
    out
}

/// PIXEL PROOF (real GPU): an HDR-bright pixel through the RAW live chain with
/// ABSENT artifacts matches the CPU tail that skips curve+LUT, while the same
/// chain fed a substituted IDENTITY curve diverges — the old substitution
/// crushed highlights via the compress knee. Non-vacuous both ways: absent≈CPU
/// within the live budget, identity≠CPU past the divergence floor.
#[test]
fn absent_look_matches_cpu_skip_while_identity_substitution_crushes() {
    let (w, h) = (8usize, 8usize);
    // HDR headroom: post-AgX gamma lands above the 0.95 compress knee, where a
    // substituted identity curve visibly bites and a skip doesn't.
    let input: Vec<f32> = std::iter::repeat([8.0f32, 8.0, 8.0, 1.0])
        .take(w * h)
        .flatten()
        .collect();
    let case = neutral_case();
    let mut absent = case.gpu_inputs_for(&input);
    absent.profile_curve_flat = Vec::new().into();
    absent.residual_lut_size = 0;
    absent.residual_lut_data = Vec::new().into();
    let gpu = run_live_chain(&input, w as u32, h as u32, &absent);
    let cpu = cpu_tail_without_look(&input, w as u32, h as u32);
    let skip_diff = max_abs_diff(&gpu, &cpu);
    eprintln!("ABSENT-LOOK [parity]: gpu-vs-cpu-skip max abs diff = {skip_diff:e}");
    assert!(
        skip_diff < LIVE_CHAIN_BUDGET,
        "absent-look GPU vs CPU skip {skip_diff} exceeds {LIVE_CHAIN_BUDGET}"
    );
    // The old behaviour, reproduced: present identity artifacts on the same
    // chain must crush past the divergence floor (else this gate is vacuous).
    let present = case.gpu_inputs_for(&input);
    let crushed = run_live_chain(&input, w as u32, h as u32, &present);
    let crush_diff = max_abs_diff(&crushed, &cpu);
    assert!(
        crush_diff > 1e-3,
        "substituted identity crushed by only {crush_diff:e} — gate is vacuous"
    );
    assert!(
        gpu[0] > crushed[0],
        "absent-look output {} must exceed identity-substituted {}",
        gpu[0],
        crushed[0]
    );
}

/// NON-RAW INPUT SHAPE (#1331, #1513, #1516): a `LinearRec2020Fp16` chain at
/// default WB must omit `capture_sharpening`, omit WB (the `wb_is_noop` gate),
/// AND omit the whole LOOK portion of the view tail — AgX (#1513) + auto-profile
/// curve + residual LUT (#1516) — leaving the colorimetric encode only
/// (display_encode + srgb_gamma), i.e. `VIEW_TAIL_PASS_COUNT - 1`. With WB
/// engaged, WB is present (temp/tint sliders must work for non-RAW too).
#[test]
fn linear_rec2020_shape_skips_capture_sharpening_look_and_keeps_wb_gated() {
    let mut case = neutral_case();
    let mut inputs = case.gpu_inputs();
    inputs.input_shape = crate::full_chain::InputShape::LinearRec2020Fp16;
    assert!(inputs.capture_sharpening.is_none());

    // A neutral RAW chain is the FULL view tail; non-RAW must be that minus AgX
    // (the curve and LUT ride inside the RAW chain's gamma pass).
    let raw_inputs = case.gpu_inputs();
    let raw_passes = build_live_chain(&raw_inputs, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        raw_passes.len(),
        VIEW_TAIL_PASS_COUNT,
        "neutral RAW chain must keep the full view tail ({VIEW_TAIL_PASS_COUNT})"
    );

    let passes = build_live_chain(&inputs, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes.len(),
        VIEW_TAIL_PASS_COUNT - 1,
        "non-RAW default-WB tail must be encode-only ({} passes); got {}",
        VIEW_TAIL_PASS_COUNT - 1,
        passes.len()
    );
    assert_eq!(
        passes.len(),
        raw_passes.len() - 1,
        "non-RAW = RAW tail minus exactly the AgX pass"
    );

    // WB engaged (temp outside the 6500±0.5 skip band) → WB included even for non-RAW.
    case.model.temperature = 4800.0;
    case.model.tint = 12.0;
    let mut inputs_wb = case.gpu_inputs();
    inputs_wb.input_shape = crate::full_chain::InputShape::LinearRec2020Fp16;

    let passes_wb = build_live_chain(&inputs_wb, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes_wb.len(),
        VIEW_TAIL_PASS_COUNT,
        "non-RAW + engaged WB must add exactly 1 pass (WB) to the encode-only tail ({}); got {}",
        VIEW_TAIL_PASS_COUNT,
        passes_wb.len()
    );

    // (c) Verify active_mask reflects the builder: WB bit (1) set, CS bit (0) clear.
    let sig_default = chain_signature(&inputs, (8, 8), TEST_SESSION_ID);
    let sig_wb_on = chain_signature(&inputs_wb, (8, 8), TEST_SESSION_ID);
    assert_ne!(
        sig_default, sig_wb_on,
        "signatures must differ when WB crosses the gate threshold"
    );
}

/// Colour-grading sub-param gating (#275): hues / balance alone must NOT
/// engage the pass — the gate is on every wheel's saturation AND
/// luminance, mirroring the raw-core stage's identity short-circuit.
#[test]
fn color_grade_hues_balance_alone_do_not_engage_the_pass() {
    let mut case = neutral_case();
    case.model.split_tone_shadow_hue = 220.0; // saturations / lums stay 0
    case.model.split_tone_highlight_hue = 40.0;
    case.model.color_grade_midtone_hue = 150.0;
    case.model.color_grade_global_hue = 310.0;
    case.model.split_tone_balance = 80.0;
    let inputs = case.gpu_inputs();
    let passes = build_live_chain(&inputs, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes.len(),
        VIEW_TAIL_PASS_COUNT,
        "hues/balance without saturation or luminance must not add a colour-grade pass"
    );
}

/// A luminance offset alone DOES engage the pass, even with every
/// saturation at zero — the third slider per wheel is a real control.
#[test]
fn color_grade_luminance_alone_engages_the_pass() {
    let mut case = neutral_case();
    case.model.color_grade_midtone_luminance = -40.0;
    let inputs = case.gpu_inputs();
    let passes = build_live_chain(&inputs, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes.len(),
        VIEW_TAIL_PASS_COUNT + 1,
        "a zone luminance offset must add the colour-grade pass"
    );
}

/// Grain sub-param gating (#1110): size / roughness alone must NOT engage
/// the pass — the gate is on `grain_amount`, mirroring the raw-core
/// stage's identity short-circuit.
#[test]
fn grain_size_roughness_alone_do_not_engage_the_pass() {
    let mut case = neutral_case();
    case.model.grain_size = 90.0; // amount stays 0
    case.model.grain_roughness = 90.0;
    let inputs = case.gpu_inputs();
    let passes = build_live_chain(&inputs, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes.len(),
        VIEW_TAIL_PASS_COUNT,
        "size/roughness without amount must not add a grain pass"
    );
}

/// Vignette sub-param gating (#1109): `vignette_feather` alone must NOT
/// engage the pass — the gate is on `vignette_amount`, mirroring the
/// raw-core stage's identity short-circuit (feather shapes the mask; with
/// amount 0 the gain field is identically 1.0).
#[test]
fn vignette_feather_alone_does_not_engage_the_pass() {
    let mut case = neutral_case();
    case.model.vignette_feather = 90.0; // amount stays 0
    let inputs = case.gpu_inputs();
    let passes = build_live_chain(&inputs, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes.len(),
        VIEW_TAIL_PASS_COUNT,
        "feather without amount must not add a vignette pass"
    );
}

/// Film-look gating (epic #2683, Task 7): a neutral case's default
/// `FullChainInputs` carries NO film LUT (`film_lut_size == 0`,
/// `film_strength == 0.0`) — the pass-count floor must stay unchanged from
/// every other neutral-case gate. Loading a LUT AND engaging strength adds
/// EXACTLY one pass; the active-mask bit (17) flips with it, so a strength
/// crossing the gate threshold lands in a fresh pool bucket.
#[test]
fn film_look_default_off_loaded_and_engaged_adds_one_pass() {
    let case = neutral_case();

    // Default inputs: no LUT loaded, strength 0 — pass count must be the
    // bare neutral view tail, same as every other still-off gate in this
    // file.
    let default_inputs = case.gpu_inputs();
    assert_eq!(default_inputs.film_lut_size, 0);
    assert_eq!(default_inputs.film_strength, 0.0);
    let default_passes = build_live_chain(&default_inputs, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        default_passes.len(),
        VIEW_TAIL_PASS_COUNT,
        "default (unloaded) film LUT must not add a pass"
    );

    // A loaded LUT (size > 0) but strength 0 must STILL be omitted — the
    // strength gate, not just the presence gate, decides inclusion.
    let mut loaded_but_zero = case.gpu_inputs();
    loaded_but_zero.film_lut_size = 5;
    loaded_but_zero.film_lut_data = vec![0.0f32; 5 * 5 * 5 * 3].into();
    let passes_zero = build_live_chain(&loaded_but_zero, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes_zero.len(),
        VIEW_TAIL_PASS_COUNT,
        "a loaded LUT at strength 0 must not add a pass"
    );

    // Loaded AND engaged: exactly one pass added.
    let mut engaged = case.gpu_inputs();
    engaged.film_lut_size = 5;
    engaged.film_lut_key = 42;
    engaged.film_lut_data = vec![0.0f32; 5 * 5 * 5 * 3].into();
    engaged.film_strength = 65.0;
    let passes_on = build_live_chain(&engaged, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes_on.len(),
        VIEW_TAIL_PASS_COUNT + 1,
        "a loaded + engaged film LUT must add exactly one pass"
    );

    // active_mask / chain_signature: engaging film look must change the
    // signature vs the default (bit 17 flips), and a DIFFERENT film_lut_key
    // at the same strength/size must ALSO change it (content-identity fold).
    let sig_default = chain_signature(&default_inputs, (8, 8), TEST_SESSION_ID);
    let sig_engaged = chain_signature(&engaged, (8, 8), TEST_SESSION_ID);
    assert_ne!(
        sig_default, sig_engaged,
        "signature must differ once film look crosses the gate threshold"
    );

    drop(passes_on);
    let mut engaged_other_look = engaged;
    engaged_other_look.film_lut_key = 7;
    let sig_other_look = chain_signature(&engaged_other_look, (8, 8), TEST_SESSION_ID);
    assert_ne!(
        sig_engaged, sig_other_look,
        "a different film_lut_key at the same mask/size must land in a fresh bucket"
    );
}

/// #3407: a model whose layers set only POINT controls keeps the historic
/// ONE-DISPATCH shape — one `LocalAdjustmentsPass` for the whole stack. A
/// model where some layer sets a SPATIAL control splits to one pass per
/// layer, because a spatial kernel has to see that layer's whole output
/// before the next layer starts.
#[test]
fn spatial_controls_split_the_local_adjustments_stage_per_layer() {
    use raw_core::types::{LocalAdjustment, PartialAdjustments, Point2};

    let layer = |a: PartialAdjustments| {
        LocalAdjustment::radial(Point2::new(0.5, 0.5), Point2::new(0.25, 0.25), a)
    };
    let point_a = layer(PartialAdjustments {
        exposure: Some(0.5),
        ..Default::default()
    });
    let point_b = layer(PartialAdjustments {
        shadows: Some(20.0),
        ..Default::default()
    });
    let spatial = layer(PartialAdjustments {
        clarity: Some(40.0),
        ..Default::default()
    });

    let case = neutral_case();
    let neutral = build_live_chain(&case.gpu_inputs(), AirlightSource::Cpu([0.0; 3])).len();

    let count = |layers: Vec<LocalAdjustment>| {
        let mut case = neutral_case();
        case.model.local_adjustments = layers;
        let inputs = case.gpu_inputs();
        let passes = build_live_chain(&inputs, AirlightSource::Cpu([0.0; 3]));
        let n = passes.len();
        drop(passes);
        n
    };

    assert_eq!(
        count(vec![point_a.clone(), point_b]),
        neutral + 1,
        "a point-only stack must stay ONE fused dispatch"
    );
    assert_eq!(
        count(vec![point_a, spatial]),
        neutral + 2,
        "a stack with a spatial layer must split to one pass per layer"
    );
}

#[test]
fn absent_auto_curve_clears_its_active_mask_bit() {
    let case = neutral_case();
    let mut inputs_absent = case.gpu_inputs();
    inputs_absent.profile_curve_flat = vec![].into();

    let passes_absent = build_live_chain(&inputs_absent, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes_absent.len(),
        VIEW_TAIL_PASS_COUNT,
        "the curve rides in the gamma pass: absence must not change the pass count"
    );

    let mask_absent = active_mask(&inputs_absent);
    assert_eq!(
        mask_absent & (1 << 20),
        0,
        "bit 20 must be clear when Auto curve is absent"
    );

    let inputs_present = case.gpu_inputs();
    assert_eq!(
        inputs_present.profile_curve_flat.len(),
        crate::PROFILE_CURVE_FLAT_LEN
    );
    let passes_present = build_live_chain(&inputs_present, AirlightSource::Cpu([0.0; 3]));
    assert_eq!(
        passes_present.len(),
        VIEW_TAIL_PASS_COUNT,
        "present curve must keep the three-pass tail"
    );

    let mask_present = active_mask(&inputs_present);
    assert_ne!(
        mask_present & (1 << 20),
        0,
        "bit 20 must be set when Auto curve is present"
    );

    let passes_full_absent = crate::full_chain::build_full_chain_passes(&inputs_absent, [0.0; 3]);
    let passes_full_present = crate::full_chain::build_full_chain_passes(&inputs_present, [0.0; 3]);
    assert_eq!(
        passes_full_absent.len() + 1,
        passes_full_present.len(),
        "full chain must omit AutoProfileCurvePass when curve is absent"
    );
}

/// #4741: a Display-P3 target with fitted Auto artifacts swaps `display_encode`
/// for the split / restore pair (one extra pass); sRGB, absent artifacts and
/// non-RAW shapes keep the existing chain, and the pool signature sees the swap.
#[test]
fn p3_target_with_auto_artifacts_adds_exactly_the_restore_pass() {
    let no_airlight = AirlightSource::Cpu([0.0; 3]);
    let case = neutral_case();
    let srgb = case.gpu_inputs();
    let mut p3 = case.gpu_inputs();
    p3.target_primaries = 1;
    assert_eq!(
        build_live_chain(&srgb, no_airlight.clone()).len(),
        VIEW_TAIL_PASS_COUNT
    );
    assert_eq!(
        build_live_chain(&p3, no_airlight.clone()).len(),
        VIEW_TAIL_PASS_COUNT + 1
    );
    assert_eq!(view_tail_pass_count(&p3), VIEW_TAIL_PASS_COUNT + 1);
    assert_ne!(
        chain_signature(&srgb, (8, 8), TEST_SESSION_ID),
        chain_signature(&p3, (8, 8), TEST_SESSION_ID),
        "the P3 Auto pair must land in a fresh pool bucket"
    );

    let mut p3_neutral = case.gpu_inputs();
    p3_neutral.target_primaries = 1;
    p3_neutral.profile_curve_flat = Vec::new().into();
    p3_neutral.residual_lut_size = 0;
    p3_neutral.residual_lut_data = Vec::new().into();
    assert_eq!(
        build_live_chain(&p3_neutral, no_airlight.clone()).len(),
        VIEW_TAIL_PASS_COUNT,
        "Neutral P3 keeps the plain display_encode"
    );

    let mut p3_nonraw = case.gpu_inputs();
    p3_nonraw.target_primaries = 1;
    p3_nonraw.input_shape = crate::full_chain::InputShape::LinearRec2020Fp16;
    assert_eq!(view_tail_pass_count(&p3_nonraw), VIEW_TAIL_PASS_COUNT - 1);
}

/// #4741 smoke on the real live chain: the P3 Auto pair runs end to end, keeps
/// the pixel count and alpha lane, and an in-gamut mid-grey agrees with sRGB.
#[test]
fn p3_auto_live_chain_runs_and_keeps_alpha() {
    let (w, h) = (4usize, 4usize);
    let input: Vec<f32> = (0..w * h)
        .flat_map(|i| [0.18, 0.18, 0.18, 0.25 + i as f32 * 0.01])
        .collect();
    let case = neutral_case();
    let mut p3 = case.gpu_inputs();
    p3.target_primaries = 1;
    let out = run_live_chain(&input, w as u32, h as u32, &p3);
    let srgb = run_live_chain(&input, w as u32, h as u32, &case.gpu_inputs());
    assert_eq!(out.len(), input.len());
    for (px, src) in out.chunks_exact(4).zip(input.chunks_exact(4)) {
        assert_eq!(px[3].to_bits(), src[3].to_bits());
    }
    assert!(
        max_abs_diff(&out, &srgb) < 2e-3,
        "neutral grey must match sRGB"
    );
}
