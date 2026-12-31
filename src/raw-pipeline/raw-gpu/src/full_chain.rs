//! Full GPU-resident develop+view chain assembly (epic #925, P4a / #992-pre).
//!
//! The capstone of P1–P3: every GPU-ported stage composed into ONE ordered
//! `Vec<Box<dyn Pass>>`, run through [`ChainRunner`] with the chain's single
//! end-of-run readback. This module is **composition only** — it does not add or
//! change any per-stage kernel; it imports the [`Pass`] each stage already
//! exposes and orders them to match `raw_core::pipeline::develop` +
//! `raw_core::pipeline::render`'s view tail.
//!
//! ## The develop order (and the gaps)
//!
//! `raw_core::pipeline::develop::develop_scene_linear_from_raw_with_quality`
//! runs, post-demosaic:
//!   linearize · demosaic · crop · baseline_exposure · WB-pre-gain ·
//!   highlight_recovery · DCP · oklab_highlight_recovery · PGTM ·
//!   **capture_sharpening** · auto_exposure · **white_balance** ·
//!   **scene_tone_controls** · **tone_curves** · **vibrance** · **saturation** ·
//!   **clarity** · **texture** · **dehaze** · **defringe** · **local_adjustments** · **vignette** ·
//!   **sharpen** · **nr_luminance** · **nr_color**
//! then `render` appends the view tail:
//!   **agx** · **split_tone** (#1111) · **film_look** (epic #2683 Task 7,
//!   gated on a loaded LUT) · **grain** (#1110) — split_tone, film_look, and
//!   grain are all display-linear, film_look sitting between split_tone
//!   (color_grade) and grain —
//!   **rec2020_to_srgb** (= [`DisplayEncodePass`]) ·
//!   **srgb_gamma_encode** (= [`SrgbGammaPass`]) · auto_profile-curve ·
//!   auto_profile-residual-LUT · **Richness** · look · dither/quantize.
//!
//! The **bold** stages are GPU-ported [`Pass`]es this module composes (in
//! exactly that order). The rest are gaps:
//!
//! - **Upstream / out of scope** (run before the post-DCP scene-linear buffer this
//!   chain takes as input): linearize, demosaic, crop, baseline_exposure,
//!   WB-pre-gain, highlight_recovery, DCP, oklab_highlight_recovery, PGTM.
//! - **In-chain, NOT GPU-ported** — P4 must run this CPU-side around the GPU
//!   chain: `auto_exposure` (a scalar mid-gray gain). `local_adjustments` was
//!   the other one until #1698 ported it; it now composes here at develop's 12b
//!   slot, gated on a non-empty layer stack.
//! - **View-tail, GPU-ported in P4a**: `srgb_gamma_encode` (= [`SrgbGammaPass`]),
//!   inserted between [`DisplayEncodePass`] and [`AutoProfileCurvePass`] — the
//!   curve + residual LUT that follow it were *fit* in gamma space, so the gamma
//!   step must precede them (matching raw-core's render tail).
//! - **View-tail, still gaps**: `look` (an empirical per-channel LUT that is a
//!   no-op post-Auto-Profile-pivot — `view::look::apply` is intentionally empty),
//!   and `dither_and_quantize` (the f32 → u8 display-OUTPUT step, P4b — outside
//!   this f32-RGBA crate's scope).
//!
//! With `srgb_gamma_encode` ported, the assembled chain's tail runs
//! `display_encode → srgb_gamma → auto_profile_curve → residual_lut → richness` — the full
//! f32 view tail (sans the f32 → u8 dither). The end-to-end parity test mirrors
//! that exactly on the CPU side (it also runs `srgb_gamma_encode` in the same
//! position) so the comparison is GPU-vs-CPU of the *same* composed stages —
//! see `full_chain/tests.rs`.
//!
//! ## Dehaze airlight
//!
//! `DehazePass` needs an atmospheric-light vector derived from the EXACT buffer
//! the chain feeds it as `src` (the post-texture buffer), because raw-core's
//! `dehaze::apply` computes its airlight internally from that same buffer. In a
//! single composed Vec the airlight isn't known until the upstream passes have
//! run, so [`build_full_chain_passes`] takes the airlight as a parameter; the
//! parity test sources it via a genuine **mid-chain GPU readback** (run the
//! pre-dehaze prefix, read back, `compute_airlight`, then run the dehaze suffix).
//! **LIVE-path (P4b) requirement:** an interactive chain cannot pay a CPU
//! readback per slider tick — it needs an on-GPU parallel reduction at dehaze's
//! position to produce the airlight without leaving the device. The readback here
//! is a HEADLESS test affordance, explicitly sanctioned for this milestone.

use crate::agx::AgxPass;
use crate::auto_profile_curve::{profile_curve_is_active, AutoProfileCurvePass};
use crate::capture_sharpening::{CaptureSharpeningParams, CaptureSharpeningPass};
use crate::chain::Pass;
use crate::clarity::ClarityPass;
use crate::color_curves::{color_curves_is_identity, ColorCurveInputs, ColorCurvesPass};
use crate::defringe::{DefringeInputs, DefringePass};
use crate::dehaze::{AirlightSource, DehazePass};
use crate::display_encode::DisplayEncodePass;
use crate::display_tone_curve::{DisplayToneCurveInputs, DisplayToneCurvePass};
use crate::film_lut::FilmLutPass;
use crate::grain::GrainPass;
use crate::local_adjustments::{local_adjustments_are_active, GpuMaskRaster, LocalAdjustmentsPass};
use crate::p3_auto::{p3_auto_is_active, p3_auto_passes, HeadroomPlane};

use crate::color_grade::ColorGradePass;
use crate::noise_reduction::{NlmColorPass, NlmLumaPass};
use crate::residual_lut::{residual_lut_is_active, ResidualLutPass};
use crate::saturation::SaturationPass;
use crate::scene_tone_controls::SceneToneControlsPass;
use crate::sharpen::SharpenPass;
use crate::srgb_gamma::SrgbGammaPass;
use crate::texture::TexturePass;
use crate::tone_curves::{ToneCurveInputs, ToneCurvesPass};
use crate::vibrance::VibrancePass;
use crate::vignette::VignettePass;
use crate::white_balance::WhiteBalancePass;

/// An ordered, owned list of chain stages. Boxed because the stages are
/// heterogeneous [`Pass`] impls; owned (not `&dyn`) so the builder can hand back
/// a self-contained Vec the caller borrows into `&dyn Pass` at run time.
pub type BoxedPasses<'a> = Vec<Box<dyn Pass + 'a>>;

/// Which local-adjustment layer's weight the chain should expose to the scope
/// pass through the alpha lane, and whether the scope pass runs at all
/// (#3272, spec §4). `layer = -1` means none — alpha stays at the upload's
/// 1.0, so the scope weighs the whole frame rather than one mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopeRequest {
    pub layer: i32,
    pub enabled: bool,
}

impl Default for ScopeRequest {
    fn default() -> Self {
        Self {
            layer: -1,
            enabled: false,
        }
    }
}

/// The slider + per-image inputs that drive the full chain. One value per GPU
/// stage, sourced from the same place the CPU oracle reads — so the GPU Vec and
/// the CPU reference can never disagree on *what* each stage does (only on the
/// float arithmetic the parity test bounds).
///
/// Per-image runtime data (the WB matrix, prepared tone curves, the Auto Profile
/// curve/LUT, capture-sharpening params) is carried pre-derived: those
/// derivations are raw-core's job and run CPU-side once, exactly as the live
/// pipeline derives them before uploading. Dehaze's airlight is the lone
/// exception — it is position-dependent (see the module docs) and supplied
/// separately to [`build_full_chain_passes`].
pub struct FullChainInputs<'a> {
    /// Pre-derived linear-Rec.2020 white-balance matrix (raw-core's
    /// `wb_cat16_matrix` or a diagonal from `wb_gains`).
    pub wb_matrix: [[f32; 3]; 3],
    /// The white-balance temperature (Kelvin) + tint the `wb_matrix` was derived
    /// from. Carried alongside the matrix so [`crate::build_live_chain`] can gate
    /// WB on raw-core's exact short-circuit predicate.
    pub wb_temperature: f32,
    pub wb_tint: f32,
    /// Scene-tone-controls sliders (exposure / brightness / highlights /
    /// shadows / whites / blacks), each `[-100, 100]` (exposure in EV).
    pub tone: [f32; 6],
    /// Full-frame pre-AE scene white, supplied by decode; never measured on GPU.
    pub whites_anchor_ev: f32,
    /// User tone-curve inputs (parametric + per-channel point curves + mode).
    pub tone_curves: ToneCurveInputs,
    pub vibrance: f32,
    pub saturation: f32,
    /// HSL 8-band sliders (#1112): per-band hue/sat/lum in [-100, 100].
    /// Scene-linear Oklab — positioned after saturation, before clarity.
    /// Order: Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta.
    pub hsl_hue: [f32; 8],
    pub hsl_sat: [f32; 8],
    pub hsl_lum: [f32; 8],
    /// Black & white mix (#276): per-band luminance weights in [-100, 100]
    /// over the SAME hue bands as `hsl_*`, plus the mode toggle. When
    /// `bw_active` the 24 HSL sliders above are inert and the stage emits a
    /// zero-chroma image.
    pub bw_mix: [f32; 8],
    pub bw_active: bool,
    pub clarity: f32,
    pub texture: f32,
    pub dehaze: f32,
    /// Local-adjustment layer stack (#1698), in the flat wire
    /// `raw_core::types::local_adjustment::flat` defines — 32 floats per layer,
    /// which is also the WGSL `array<Layer>` storage layout, so nothing is
    /// re-packed between the FFI boundary and the bind group. Empty (the
    /// default for every caller that has no masks) means the stage is a
    /// bit-identical no-op and the pass is omitted. Runs at develop's 12b slot,
    /// between dehaze and vignette.
    pub local_adjustments: Vec<f32>,
    /// Vignette (#1109): amount [-100, 100] (negative darkens corners) and
    /// feather [0, 100] (mask transition width). Runs between dehaze and
    /// sharpen — develop's 12c position.
    pub vignette_amount: f32,
    pub vignette_feather: f32,
    /// Film grain (#1110): amount/size/roughness [0, 100]. Display-linear —
    /// runs in the view tail between agx and display_encode.
    pub grain_amount: f32,
    pub grain_size: f32,
    pub grain_roughness: f32,
    /// Colour grading (#275): hues in degrees [0, 360], saturations
    /// [0, 100], luminances [-100, 100], balance [-100, 100].
    /// Display-linear Oklab three-zone tint — runs in the view tail
    /// between agx and grain. Shadow/highlight hue+sat and the balance
    /// keep the `split_tone_*` names because they are ACR's
    /// `crs:SplitToning*` sliders, exactly as ACR's Color Grading panel
    /// stores them.
    pub split_tone_shadow_hue: f32,
    pub split_tone_shadow_saturation: f32,
    pub split_tone_highlight_hue: f32,
    pub split_tone_highlight_saturation: f32,
    pub split_tone_balance: f32,
    pub color_grade_shadow_luminance: f32,
    pub color_grade_midtone_hue: f32,
    pub color_grade_midtone_saturation: f32,
    pub color_grade_midtone_luminance: f32,
    pub color_grade_highlight_luminance: f32,
    pub color_grade_global_hue: f32,
    pub color_grade_global_saturation: f32,
    pub color_grade_global_luminance: f32,
    pub sharpen_amount: f32,
    pub sharpen_radius: f32,
    pub sharpen_detail: f32,
    pub sharpen_masking: f32,
    pub nr_luminance: f32,
    pub nr_color: f32,
    /// #3875 output pixels per developed full-frame pixel; native crops use 1.
    pub nr_sampling_scale: f32,
    /// The buffer's top-left in the developed frame (only its parity is read),
    /// so a native-density buffer cut from or oriented away from the export's
    /// frame uses the export's chroma NR grid (#6246). `[0, 0]` for a
    /// sensor-framed whole frame.
    pub nr_grid_origin: [i32; 2],
    /// AgX contrast slider (routed to the sigmoid slope).
    pub contrast: f32,
    /// Capture-sharpening params, `Some` only when the stage runs (mirrors
    /// develop's `capture_sharpening_params_from_model(model)` gate — `None` ⇒ the
    /// pass is omitted, exactly as develop omits the stage).
    pub capture_sharpening: Option<CaptureSharpeningParams>,
    /// Flat Auto Profile curve ([`crate::PROFILE_CURVE_FLAT_LEN`] floats).
    /// EMPTY = absent (Neutral/unfitted): composers omit the pass (raw-core's
    /// `if let Some` skip). Never substitute identity (knee crushes 1.0→0.975).
    pub profile_curve_flat: std::borrow::Cow<'a, [f32]>,
    /// Residual LUT edge; 0 + empty data = absent: composers omit the pass.
    pub residual_lut_size: usize,
    /// Residual LUT flat grid (`size³ × 3` floats).
    pub residual_lut_data: std::borrow::Cow<'a, [f32]>,
    /// Target display primaries for the `display_encode` view-tail stage
    /// (ticket #1337): `0` = sRGB (default, legacy-compatible), `1` = Display P3.
    ///
    /// C FFI / WASM callers that zero-initialise the struct get `0` ⇒ sRGB,
    /// which is bit-identical to the pre-#1337 output. Rust callers must
    /// include this field explicitly — `FullChainInputs` does not impl
    /// `Default`, so `..Default::default()` is not available.
    pub target_primaries: u32,
    /// How the uploaded scene-linear buffer was produced — determines which
    /// leading stages (WB / DCP / AE) the live builder may skip (#1331).
    /// Appended at the struct tail after `target_primaries` (append-only convention);
    /// the default `PostDcpRec2020Fp16` is the historic value — all existing callers
    /// that leave it at zero-init preserve the current RAW behaviour exactly.
    pub input_shape: InputShape,
    /// The frame's DNG NoiseProfile (`RawImage::noise_profile`), flat — empty
    /// when the file carries none. Feeds the NR stages' PER-PIXEL modulation
    /// (#1714): raw-core's CPU NLM scales `h` and the search radius per pixel off
    /// this, so a GPU chain that doesn't carry it denoises differently from the
    /// develop/export path on any profile-carrying RAW. Appended at the struct
    /// tail per the append-only convention; empty = raw-core's `None`: the ISO-only
    /// fallback at a known ISO (#4638), the flat filter at ISO 0.
    pub noise_profile: Vec<f32>,
    /// `RawImage::iso`, paired with `noise_profile` (raw-core treats 0 as
    /// "unknown" and zeroes the profile coefficients).
    pub iso: u32,
    /// Film-look blend strength, 0..100 nominal (epic #2683, Task 7).
    /// Display-linear — runs between `color_grade` and `grain` in the view
    /// tail. Appended at the struct tail per the append-only convention.
    pub film_strength: f32,
    pub portra: Option<crate::agx::PortraView>,
    /// Film-look LUT node count per axis. `0` (paired with an empty
    /// `film_lut_data`) means "no look loaded" — the composition builder
    /// ([`build_split`]) omits [`FilmLutPass`] entirely rather than binding
    /// an empty grid, mirroring `local_adjustments`'s data-presence gate.
    pub film_lut_size: u32,
    /// A content-identity key for the loaded film LUT (e.g. a hash of the
    /// `.mlut` bytes / catalog id) — NOT the grid data itself. Folded into
    /// [`crate::chain_signature`] (via the live chain) so switching to a
    /// DIFFERENT look within a session lands in a fresh pool bucket instead
    /// of reusing a cached bind group still pointing at the old grid.
    pub film_lut_key: u32,
    /// Flat film-look grid (`film_lut_size`³ × 3 floats, layout
    /// `((b*N+g)*N+r)*3+c`). Empty = off (paired with `film_lut_size == 0`).
    pub film_lut_data: std::borrow::Cow<'a, [f32]>,
    /// Display-referred point-curve inputs (#2232, `crs:ToneCurvePV2012*`).
    /// Runs post-AgX, before `color_grade` — a DIFFERENT quantity from
    /// `tone_curves` above (which runs pre-AgX in scene-linear light).
    /// Appended at the struct tail per the append-only convention; the
    /// default (all four curves empty) is identity.
    pub display_tone_curves: DisplayToneCurveInputs,
    /// Rasters a `KIND_BITMAP` record in `local_adjustments` may resolve its
    /// `raster_id` against (#3271). Empty is the common case (no bitmap mask,
    /// or none registered yet) — [`LocalAdjustmentsPass::new`] then resolves
    /// every bitmap record to weight 0 rather than falling back to a global
    /// correction. Appended at the struct tail per the append-only
    /// convention.
    pub mask_rasters: Vec<GpuMaskRaster>,
    /// The vectorscope scope pass request (#3272). `ScopeRequest::default()`
    /// (disabled) omits the pass entirely — see [`build_live_chain`] /
    /// [`build_full_chain_passes`]. Appended at the struct tail per the
    /// append-only convention.
    pub scope: ScopeRequest,
    /// Defringe sliders (#3411), already resolved by
    /// `raw_core::stages::defringe::params_from_model` — strengths are
    /// `amount / 20`, band edges are ACR's `[0, 100]` axis values. Runs at
    /// develop's 12a slot, between dehaze and local adjustments.
    /// `DefringeInputs::default()` (both strengths 0) omits the pass
    /// entirely in BOTH builders, exactly as raw-core's stage
    /// short-circuits — so a stale caller that zero-fills this field gets
    /// bit-identical pre-#3411 output. Appended at the struct tail per the
    /// append-only convention.
    pub defringe: DefringeInputs,
    /// EXIF tag (1..=8) taking the uploaded buffer to the upright frame (#4426).
    pub mask_orientation: u32,
    /// Colour-grading zone-isolation controls (#5040). Zero-filled `(0, 0, 0)`
    /// resolves to `(100.0, MIDTONE_ANCHOR_L, MIDTONE_ANCHOR_L)`.
    pub color_grade_blending: f32,
    pub color_grade_shadow_edge: f32,
    pub color_grade_highlight_edge: f32,
    /// Oklab secondary color curves (#5041, Stage 22b).
    pub color_curves: ColorCurveInputs<'a>,
    /// `Some` marks the uploaded buffer as a capture result (#5376): the
    /// live builder runs the creative stage in place of the white-balance
    /// pass and leaves capture sharpening to the capture stage.
    pub creative: Option<crate::CreativeInputs<'a>>,
    /// Signed Richness in UI units [-100, 100], applied in encoded sRGB
    /// after Auto and before the optional P3 headroom restore. Zero bypasses it.
    pub richness: f32,
    /// Where the uploaded buffer sits in the developed frame. `None` is a
    /// whole frame, the only form every host but the cropped web live
    /// session uses.
    pub window: Option<FrameWindow>,
}

/// A buffer cut out of a larger developed frame, in that frame's pixels and
/// framing: what every stage whose result depends on a pixel's place needs.
/// The host carries enough margin for the neighbourhood stages, and must not
/// pass a window with dehaze engaged (its map is measured over the frame).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameWindow {
    pub origin: (u32, u32),
    pub frame: (u32, u32),
}

impl FrameWindow {
    pub(crate) fn resolve(window: Option<Self>, dims: (u32, u32)) -> Self {
        window.unwrap_or(Self {
            origin: (0, 0),
            frame: dims,
        })
    }
}

mod shape;
pub use shape::InputShape;

mod slider_groups;
pub use slider_groups::color_grade_sliders;
pub(crate) use slider_groups::hsl_pass_for;

/// Passing `airlight` builds the `DehazePass` at the head of the suffix.
pub fn build_full_chain_passes<'a>(
    inputs: &'a FullChainInputs<'_>,
    airlight: [f32; 3],
) -> BoxedPasses<'a> {
    let (prefix, suffix) = build_split(inputs, airlight);
    let mut all = prefix;
    all.extend(suffix);
    all
}

/// The split builder (see [`build_full_chain_passes`]). Returns the pre-dehaze
/// prefix and the dehaze+suffix as two Vecs so a caller that needs the
/// mid-chain airlight readback can run the prefix first, then build the suffix's
/// `DehazePass` from the read-back buffer. Concatenated, the two are exactly the
/// single full chain.
//
// The push-after-Vec::new pattern (vs a `vec![]` literal) is deliberate: the
// capture_sharpening pass is conditionally pushed, and the stage-per-line shape
// keeps the develop-order assembly legible (one push = one stage, in order).
#[allow(clippy::vec_init_then_push)]
pub fn build_split<'a>(
    inputs: &'a FullChainInputs<'_>,
    airlight: [f32; 3],
) -> (BoxedPasses<'a>, BoxedPasses<'a>) {
    // --- Prefix: capture_sharpening (FIRST, matching develop's 04b placement,
    //     pre-WB/pre-auto-exposure) through texture. Everything dehaze's
    //     airlight must be measured downstream of. ---
    let mut prefix: BoxedPasses = Vec::new();
    if let Some(params) = inputs.capture_sharpening {
        prefix.push(Box::new(CaptureSharpeningPass { params }));
    }
    prefix.push(Box::new(WhiteBalancePass {
        matrix: inputs.wb_matrix,
    }));
    prefix.push(Box::new(SceneToneControlsPass {
        exposure: inputs.tone[0],
        brightness: inputs.tone[1],
        highlights: inputs.tone[2],
        shadows: inputs.tone[3],
        blacks: inputs.tone[5],
        window: inputs.window,
    }));
    prefix.push(Box::new(ToneCurvesPass {
        inputs: &inputs.tone_curves,
    }));
    prefix.push(Box::new(VibrancePass {
        vibrance: inputs.vibrance,
    }));
    prefix.push(Box::new(SaturationPass {
        saturation: inputs.saturation,
    }));
    // HSL (#1112) / black & white (#276) — scene-linear, after saturation,
    // before clarity.
    prefix.push(Box::new(hsl_pass_for(inputs)));
    if !color_curves_is_identity(&inputs.color_curves) {
        prefix.push(Box::new(ColorCurvesPass {
            inputs: &inputs.color_curves,
        }));
    }
    prefix.push(Box::new(ClarityPass {
        clarity: inputs.clarity,
    }));
    prefix.push(Box::new(TexturePass {
        texture: inputs.texture,
    }));

    // --- Suffix: dehaze (airlight from the prefix output) → sharpen → NR →
    //     view tail (agx → display_encode → srgb_gamma → auto_profile_curve →
    //     residual_lut). look / dither are gaps (module docs). ---
    let mut suffix: BoxedPasses = Vec::new();
    // P4a is the headless COMPOSITION gate (no live loop), so it always supplies a
    // CPU airlight measured from the post-prefix buffer (#1033's on-GPU source is
    // the live path's concern, selected by `build_live_split`).
    suffix.push(Box::new(DehazePass {
        dehaze: inputs.dehaze,
        airlight: AirlightSource::Cpu(airlight),
    }));
    // Defringe (#3411) — develop's 12a position, between dehaze and local
    // adjustments. Gated even in the composition builder for the same reason
    // `local_adjustments` below is: at zero strength the stage is a true
    // bit-exact no-op in raw-core too, so there is no "always push it" form
    // to compose, and pushing it would only pay a dispatch for nothing.
    if inputs.defringe.is_engaged() {
        suffix.push(Box::new(DefringePass {
            inputs: inputs.defringe,
        }));
    }
    // Local adjustments (#1698) — develop's 12b position, between dehaze and
    // vignette. Unlike the other passes here this one IS gated even in the
    // composition builder: `LocalAdjustmentsPass` needs a non-empty storage
    // buffer to bind, and an empty stack is a true no-op in raw-core too, so
    // there is no "always push it" form to compose.
    if local_adjustments_are_active(&inputs.local_adjustments, inputs.scope.layer) {
        suffix.push(Box::new(
            LocalAdjustmentsPass::new(&inputs.local_adjustments, &inputs.mask_rasters)
                .with_scope_layer(inputs.scope.layer)
                .with_orientation(inputs.mask_orientation)
                .with_window(inputs.window),
        ));
    }
    // Vignette (#1109) — develop's 12c position: after local_adjustments,
    // before sharpen.
    suffix.push(Box::new(VignettePass {
        amount: inputs.vignette_amount,
        feather: inputs.vignette_feather,
        window: inputs.window,
    }));
    suffix.push(Box::new(SharpenPass {
        amount: inputs.sharpen_amount,
        radius: crate::sharpen::radius_at_scale(inputs.sharpen_radius, inputs.nr_sampling_scale),
        detail: inputs.sharpen_detail,
        masking: inputs.sharpen_masking,
    }));
    suffix.push(Box::new(NlmLumaPass {
        nr_luminance: inputs.nr_luminance,
        noise_profile: inputs.noise_profile.as_slice().into(),
        iso: inputs.iso,
    }));
    suffix.push(Box::new(NlmColorPass {
        sampling_scale: inputs.nr_sampling_scale,
        grid_origin: inputs.nr_grid_origin,
        nr_color: inputs.nr_color,
        noise_profile: inputs.noise_profile.as_slice().into(),
        iso: inputs.iso,
    }));
    // View tail: AgX for every profile. Auto and Neutral differ only in the
    // Auto Profile tail layered on below; the AcrMatch branch that used to
    // switch this to a baked LUT was retired in #2312.
    suffix.push(film_view_pass(inputs));
    // Display-referred point curves (#2232, `crs:ToneCurvePV2012*`) —
    // post-AgX, before color_grade (raw-core's `pipeline::render` 16a0
    // position). A DIFFERENT quantity from `tone_curves` in the prefix
    // above (pre-AgX, scene-linear).
    suffix.push(Box::new(DisplayToneCurvePass {
        inputs: &inputs.display_tone_curves,
    }));
    // Colour grading (#275) — display-linear Oklab three-zone tint,
    // post-AgX, before grain (the render tail's 16a position).
    suffix.push(Box::new(ColorGradePass {
        sliders: color_grade_sliders(inputs),
    }));
    // Film look (epic #2683, Task 7) — display-linear, post-color_grade,
    // pre-grain (raw-core's `render` runs it between the two — module docs
    // there). Gated on the grid being PRESENT (`film_lut_size > 0`): an empty
    // film LUT has no data to bind, so this composer omits the pass rather
    // than binding an empty buffer — the same data-presence gate
    // `local_adjustments` uses above, and the Auto Profile look below.
    if inputs.portra.is_none() && inputs.film_lut_size > 0 {
        suffix.push(Box::new(FilmLutPass {
            size: inputs.film_lut_size,
            strength: inputs.film_strength,
            data: inputs.film_lut_data.as_ref().into(),
        }));
    }
    // Film grain (#1110) — display-linear, post-AgX, before the target
    // gamut (the render tail's 16b position).
    suffix.push(Box::new(GrainPass {
        amount: inputs.grain_amount,
        size: inputs.grain_size,
        roughness: inputs.grain_roughness,
        window: inputs.window,
    }));
    // target_primaries from FullChainInputs (#1337). The full-chain headless
    // path defaults to 0 (sRGB) via FullChainInputs::default; the live path
    // reads it from inputs.
    let p3_auto = p3_auto_is_active(inputs).then(|| p3_auto_passes(HeadroomPlane::default()));
    match &p3_auto {
        Some((split, _)) => suffix.push(Box::new(split.clone())),
        None => suffix.push(Box::new(DisplayEncodePass {
            target_primaries: inputs.target_primaries,
        })),
    }
    // srgb_gamma_encode: per-channel IEC OETF before Auto Profile tail.
    // AutoProfileCurvePass is omitted when absent (#4216).
    suffix.push(Box::new(SrgbGammaPass));
    // Auto Profile look — presence-gated per artifact (raw-core's `if let
    // Some` skips); absence is empty/0, never substituted identity (knee).
    if profile_curve_is_active(&inputs.profile_curve_flat) {
        suffix.push(Box::new(AutoProfileCurvePass {
            flat_curve: inputs.profile_curve_flat.as_ref().into(),
        }));
    }
    if residual_lut_is_active(inputs.residual_lut_size, &inputs.residual_lut_data) {
        suffix.push(Box::new(ResidualLutPass {
            size: inputs.residual_lut_size,
            data: inputs.residual_lut_data.as_ref().into(),
        }));
    }
    if inputs.richness_is_active() {
        suffix.push(Box::new(crate::gamma_look::RichnessPass(inputs.richness)));
    }
    if let Some((_, restore)) = p3_auto {
        suffix.push(Box::new(restore));
    }

    (prefix, suffix)
}

// Shared test-support harness (CPU oracle + `Case` + the scene-linear fixture),
// declared once here and reached by BOTH this module's `tests.rs` and the P4b
// `live_chain/tests.rs` via `crate::full_chain::oracle::*` — so the live gate
// drives the same reference rather than a drifting copy. Test+native only.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "full_chain/oracle.rs"]
pub(crate) mod oracle;

// Parity tests live in a sibling file to keep this module under the 600-LOC
// budget (mirrors clarity / dehaze's tests.rs split). Native test builds only —
// the headless GPU harness has no wasm path.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "full_chain/tests.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "full_chain/tests_absent_curve.rs"]
mod tests_absent_curve;
pub(crate) fn film_view_pass(inputs: &FullChainInputs<'_>) -> Box<dyn crate::Pass> {
    let agx = AgxPass {
        contrast: inputs.contrast,
        whites: crate::whites_anchor::resolve(inputs.tone[4], inputs.whites_anchor_ev),
    };
    match inputs.portra {
        Some(stock) => Box::new(crate::agx::PortraPass {
            agx,
            stock,
            window: inputs.window,
        }),
        None => Box::new(agx),
    }
}
