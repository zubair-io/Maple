//! `GpuContext` — the device/queue handle every GPU resource borrows.
//!
//! Wraps P0's instance/adapter/device/queue setup (epic #925) behind a reusable
//! type so `GpuImage`, `ChainRunner`, and the passes can share one device. The
//! exposure compute pipeline is compiled lazily and cached here (one WGSL
//! compile per context, not per pass) so the substrate P1b (#988) / P1c (#989)
//! consume is genuinely reusable rather than recompiling the kernel every
//! dispatch.

use crate::frame_pool::FramePool;
use std::cell::{Cell, OnceCell, RefCell};
use std::sync::Arc;

/// Shared device/queue handles plus lazily-compiled, cached compute pipelines.
/// Hosts may give clones of the handles to their UI renderer while retaining
/// this single-threaded compute owner (#4317); no device or image is duplicated.
///
/// Construct once (`new_blocking` on native, `new_async` anywhere) and share by
/// reference. `Send` but not `Sync` — the cached-pipeline `OnceCell` and the
/// `RefCell` frame pool are single-threaded, so one render is in flight at a
/// time; the headless harness and the P1b/P1c display owners are
/// single-threaded around the GPU, matching wgpu's per-thread submission model.
/// (`Send` is load-bearing for the FFI's process-wide `Mutex`-guarded shared
/// slot (#1769), which moves the context between locked FFI entries — the
/// pool's refcounted handles are `Arc`, not `Rc`, precisely so no
/// `unsafe impl Send` is needed there.)
pub struct GpuContext {
    pub device: Arc<wgpu::Device>,
    pub queue: Arc<wgpu::Queue>,
    /// The wgpu instance the adapter was requested from. Held so the present
    /// paths (`CAMetalLayer` #1028 / web canvas #1029) can create their surface
    /// from THIS SAME instance — otherwise `surface.get_capabilities(&adapter)`
    /// panics with `Adapter[Id(…)] does not exist` (#1240). Adapters belong to
    /// the instance that produced them; mixing a surface from a fresh instance
    /// with this instance's adapter trips wgpu's per-instance hub registry.
    pub instance: Arc<wgpu::Instance>,
    /// The adapter the device was created from. Held so a display surface (the
    /// P4b present paths — Apple `CAMetalLayer` #1028, web canvas #1029) can query
    /// `Surface::get_capabilities(&adapter)` and configure itself on THIS device
    /// (the live chain's f32 buffer lives here, so the present pass that samples
    /// it must run on the same device). The headless paths never touch it; it is
    /// `Send`/`Sync`, so holding it does not change the context's threading model.
    pub adapter: Arc<wgpu::Adapter>,
    /// Lazily-compiled exposure compute pipeline (`exposure.wgsl`). Built on
    /// first use via [`GpuContext::exposure_pipeline`] and reused thereafter.
    #[cfg(any(target_vendor = "apple", test))]
    pub(crate) histogram_pipeline: OnceCell<wgpu::ComputePipeline>,
    pub(crate) shown_part_pipeline: OnceCell<wgpu::ComputePipeline>,
    pub(crate) exposure_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled vibrance compute pipeline (`vibrance.wgsl` + the
    /// generated color matrices). The P2 template (#990); built on first use
    /// via [`GpuContext::vibrance_pipeline`].
    pub(crate) vibrance_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled white-balance compute pipeline (`white_balance.wgsl`).
    /// A P2 scene-linear stage (#990); a pure per-pixel 3×3 matmul, so it needs
    /// no generated color matrices (the WB matrix is a per-pass uniform). Built
    /// on first use via [`GpuContext::white_balance_pipeline`].
    pub(crate) white_balance_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled `creative_dcp.wgsl` (#5376).
    pub(crate) creative_dcp_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled scene-tone-controls compute pipeline
    /// (`scene_tone_controls.wgsl`). A P2 scene-linear stage (#990); five
    /// luma-coupled tone steps, no Oklab, so no generated color matrices. Built
    /// on first use via [`GpuContext::scene_tone_controls_pipeline`].
    pub(crate) scene_tone_controls_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled vignette compute pipeline (`vignette.wgsl`). The #1109
    /// scene-linear radial gain — a windowed point op, no Oklab, so no
    /// generated color matrices. Built on first use via
    /// [`GpuContext::vignette_pipeline`].
    pub(crate) vignette_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled local-adjustments compute pipeline
    /// (`local_adjustments.wgsl` + the generated color matrices). The #1698
    /// vector-mask rasterizer: it rasterizes each layer's linear/radial mask
    /// and applies the layer's nine controls weighted by that mask, all in one
    /// dispatch. Rounds pixels through Oklab (saturation / vibrance), so it
    /// needs the generated matrices. Built on first use via
    /// [`GpuContext::local_adjustments_pipeline`].
    pub(crate) local_adjustments_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled film-grain compute pipeline (`grain.wgsl`). The #1110
    /// display-linear deterministic hash noise — a windowed point op, no
    /// Oklab. Built on first use via [`GpuContext::grain_pipeline`].
    pub(crate) grain_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled colour-grading compute pipeline (`color_grade.wgsl`
    /// + the generated color matrices). The #275 display-linear Oklab
    /// three-zone tint. Built on first use via
    /// [`GpuContext::color_grade_pipeline`].
    pub(crate) color_grade_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled 8-band HSL compute pipeline (`hsl.wgsl` + the generated
    /// color matrices). The #1112 scene-linear Oklab HSL stage. Built on first
    /// use via [`GpuContext::hsl_pipeline`].
    pub(crate) hsl_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled Oklab secondary color curves pipeline (`color_curves.wgsl`, #5041).
    pub(crate) color_curves_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled masked shadows/highlights compute pipeline
    /// (`scene_tone_sh.wgsl`, #1103): one tone step through the tonal detail
    /// mask (blurred-luma regional vs per-pixel mix). Built on first use via
    /// [`GpuContext::scene_tone_sh_pipeline`].
    pub(crate) scene_tone_sh_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled display-encode compute pipeline (`display_encode.wgsl` +
    /// the generated color matrices). A P2 view-transform stage (#990):
    /// Rec.2020 → sRGB + Oklab gamut compression, so it concats the generated
    /// matrices like vibrance. Built on first use via
    /// [`GpuContext::display_encode_pipeline`].
    pub(crate) display_encode_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// P3 Auto split / restore entry points of `display_encode.wgsl` (#4741).
    pub(crate) p3_auto_split_pipeline: OnceCell<wgpu::ComputePipeline>,
    pub(crate) p3_auto_restore_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// The live chain's fused sRGB gamma + Auto look (`gamma_look.wgsl`, #6242).
    pub(crate) gamma_look_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Standalone encoded-RGB entry of the same shader, for the full chain.
    pub(crate) richness_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled sRGB gamma-encode compute pipeline (`srgb_gamma.wgsl`). A
    /// P4a view-tail stage (#992-pre): the per-channel IEC 61966-2-1 OETF
    /// (`raw_core::view::encode::srgb_gamma_encode`). Pure per-channel transfer,
    /// no Oklab — so, like exposure / scene_tone_controls, the kernel compiles
    /// standalone with no generated-color-matrix concat. Built on first use via
    /// [`GpuContext::srgb_gamma_pipeline`].
    pub(crate) srgb_gamma_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled saturation compute pipeline (`saturation.wgsl` + the
    /// generated color matrices). A P2 scene-linear stage (#990): Oklab chroma
    /// scale + a gamut-hull bisection, so it concats the generated matrices like
    /// vibrance. Built on first use via [`GpuContext::saturation_pipeline`].
    pub(crate) saturation_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled defringe compute pipeline (`defringe.wgsl` + the
    /// generated color matrices). Serves BOTH the per-mask control (#3407)
    /// and the global ACR bands (#3411): a relative luma gradient drives an
    /// Oklab chroma suppression, optionally narrowed to a hue band, so it
    /// concats the generated matrices like saturation. Built on first use
    /// via [`GpuContext::defringe_pipeline`].
    pub(crate) defringe_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled per-mask spatial blend pipeline
    /// (`local_spatial_blend.wgsl`, #3407). A pure lerp of three RGBA inputs
    /// — no colour maths — so it compiles standalone with no generated
    /// matrix concat. Built on first use via
    /// [`GpuContext::local_spatial_blend_pipeline`].
    pub(crate) local_spatial_blend_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled Auto Profile curve compute pipeline
    /// (`auto_profile_curve.wgsl` + the generated color matrices). A P2
    /// view-transform stage (#990): the per-pixel fitted tone curve
    /// (`compress_input` + per-channel eval + matrix + Oklab corrections), NOT
    /// the residual 3D LUT. Concats the generated matrices like vibrance (the
    /// Oklab correction path). Built on first use via
    /// [`GpuContext::auto_profile_curve_pipeline`].
    pub(crate) auto_profile_curve_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled AgX view-transform compute pipeline (`agx.wgsl` + the
    /// generated color matrices + the generated AgX coeffs). A P2
    /// view-transform stage (#990): inset -> log encode -> ratio-preserving
    /// sigmoid (sampling the baked LUT) -> outset -> Oklab hue-preserving
    /// gamut compression. Concats BOTH generated WGSL modules (Oklab pair +
    /// AgX matrices/scalars) ahead of the kernel, and uses a 4-binding layout
    /// (params uniform + src/dst storage + the baked-LUT storage buffer).
    /// Built on first use via [`GpuContext::agx_pipeline`].
    pub(crate) agx_pipeline: OnceCell<wgpu::ComputePipeline>,
    pub(crate) portra_agx_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled residual-LUT compute pipeline (`residual_lut.wgsl`). A P2
    /// view-transform stage (#990): the per-image residual 3D LUT (#924) sampled
    /// by trilinear interpolation. Pure lookup — no Oklab — so, like exposure /
    /// white_balance, the kernel compiles standalone with no generated-matrix
    /// concat. Uses a 4-binding layout (params uniform + src/dst storage + the
    /// per-image grid storage buffer). Built on first use via
    /// [`GpuContext::residual_lut_pipeline`].
    pub(crate) residual_lut_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled film-look compute pipeline (`film_lut.wgsl`, epic
    /// #2683 Task 7). A display-linear view-tail stage: a baked `.mlut`
    /// film-print grid sampled by tetrahedral interpolation in encoded-sRGB
    /// space, blended back by `strength`. Needs the generated color-matrix
    /// module (`mul_rec2020_to_srgb` / `mul_srgb_to_rec2020`), so — like
    /// vibrance / display_encode — it compiles via `compile_with_matrices`.
    /// 4-binding layout (params uniform + src/dst storage + the per-look
    /// grid storage buffer). Built on first use via
    /// [`GpuContext::film_lut_pipeline`].
    pub(crate) film_lut_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled tone-curves compute pipeline (`tone_curves.wgsl`). A P2
    /// scene-linear stage (#990): the parametric region sliders + per-channel
    /// point curves, evaluated from CPU-prepared Fritsch-Carlson curves uploaded
    /// to a storage buffer. Luma coupling uses the inlined Rec.2020 weights, so —
    /// like exposure / white_balance — the kernel compiles standalone with no
    /// generated-color-matrix concat. 4-binding layout (params uniform + src/dst
    /// storage + the prepared-curve-slots storage buffer). Built on first use via
    /// [`GpuContext::tone_curves_pipeline`].
    pub(crate) tone_curves_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled display-referred tone-curves compute pipeline (#2232,
    /// `display_tone_curve.wgsl`). Same fixed-stride prepared-curve-slot
    /// storage-buffer shape as `tone_curves_pipeline` (4 slots — master, R,
    /// G, B — instead of 5, and no `REF_MAX` rescale). Built on first use via
    /// [`GpuContext::display_tone_curve_pipeline`].
    pub(crate) display_tone_curve_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled separable box-blur compute pipeline (`box_blur.wgsl`). The
    /// P2 wave-3b SPATIAL primitive (#990): a one-axis-per-dispatch box blur of a
    /// scalar f32 plane, mirroring `raw_core::stages::blur::box_blur_channel`'s
    /// shrinking-window border policy. Reused by every guided-filter / spatial
    /// stage (clarity, texture, and the P3 spatial filters). Standalone kernel
    /// (no generated matrices). 3-binding layout (params uniform + in/out f32
    /// storage). Built on first use via [`GpuContext::box_blur_pipeline`].
    pub(crate) box_blur_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled guided-filter luma-extract pipeline (`guided_luma.wgsl`).
    /// A P2 wave-3b spatial helper (#990): RGBA → (luma, luma²) scalar planes for
    /// the self-guided base/detail decomposition shared by clarity / texture.
    /// 4-binding layout (params uniform + RGBA-in storage + two f32-out storage).
    pub(crate) guided_luma_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled guided-filter coefficient pipeline (`guided_ab.wgsl`). A
    /// P2 wave-3b spatial helper (#990): the self-guided `a`/`b` derivation from
    /// the box-blurred (mean_i, mean_ii) planes. 5-binding layout (params uniform
    /// + two f32-in storage + two f32-out storage).
    pub(crate) guided_ab_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled guided-filter combine pipeline (`guided_combine.wgsl`). A
    /// P2 wave-3b spatial helper (#990): the clarity/texture base/detail recombine
    /// (`out = orig * (boost / luma)`, identity for `luma <= LUMA_FLOOR` — #1088).
    /// A MULTI-INPUT pass — the first kernel to read the original image AND
    /// derived planes simultaneously, the pattern dehaze + P3 reuse. 5-binding
    /// layout (params uniform + RGBA-orig + two f32-in + RGBA-out storage).
    pub(crate) guided_combine_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled dehaze min-filter pipeline (`dehaze_min.wgsl`). The P2
    /// wave-3b dehaze stage (#990): a DIRECT 2D 15×15 window min over the image,
    /// serving both the dark channel (mode 0) and the transmission map (mode 1,
    /// airlight in the uniform) — clamp-to-edge borders, distinct from the box
    /// blur's shrinking window. 3-binding layout (params uniform + RGBA-in + f32-out).
    pub(crate) dehaze_min_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled dehaze guided-filter products pipeline
    /// (`dehaze_products.wgsl`). A P2 wave-3b dehaze helper (#990): packs the four
    /// pre-blur quantities of the GENERAL guided filter (guide=luma, p=t) into two
    /// vec2 planes — m1=(luma, t), m2=(luma·t, luma²) — so the a/b kernel fits 4
    /// storage. 5-binding layout (params uniform + RGBA-in + t-in + two vec2-out).
    pub(crate) dehaze_products_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled vec2 separable box-blur pipeline (`box_blur_vec2.wgsl`).
    /// A P2 wave-3b dehaze helper (#990): the vec2 sibling of `box_blur.wgsl`,
    /// blurring dehaze's packed (i,p)/(ip,ii) mean-planes in half the dispatches.
    /// Same shrinking-window border policy. 3-binding layout (params uniform +
    /// vec2-in + vec2-out).
    pub(crate) box_blur_vec2_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled dehaze guided-filter coefficient pipeline
    /// (`dehaze_guided_ab.wgsl`). A P2 wave-3b dehaze helper (#990): the GENERAL
    /// (guide != p) a/b derivation from the packed blurred means, written packed
    /// as ab=(a,b). 4-binding layout (params uniform + two vec2-in + vec2-out).
    pub(crate) dehaze_guided_ab_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled dehaze sky-mask pipeline (`dehaze_sky_mask.wgsl`). A P2
    /// wave-3b dehaze helper (#990): the raw smoothstep sky/no-dark-pixel mask
    /// (issue #272) over the dark channel; the softening blur reuses the scalar
    /// box blur. 3-binding layout (params uniform + dc-in + mask-out).
    pub(crate) dehaze_sky_mask_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled dehaze recovery pipeline (`dehaze_recover.wgsl`). A P2
    /// wave-3b dehaze helper (#990): the final MULTI-INPUT scene recovery —
    /// reconstructs t_refined from the packed guided coefficients, applies
    /// `J=(I-A)/t_eff+A`, and blends by the sky mask. 6-binding layout (params
    /// uniform + airlight uniform + RGBA-orig + ab-in + sky-in + RGBA-out — the
    /// airlight rides a SECOND uniform, so storage stays at 4 / the cap; #1033).
    pub(crate) dehaze_recover_pipeline: OnceCell<wgpu::ComputePipeline>,
    pub(crate) dehaze_downsample_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled on-GPU airlight histogram pipeline (`airlight_hist.wgsl`).
    /// The dehaze C5b reduction (epic #925 P4b / #1033): an atomic histogram of the
    /// dark channel, stage 1 of computing the atmospheric light A on-device (no
    /// GPU→CPU readback). Standalone kernel. 2-binding storage layout (dc-in +
    /// atomic-histogram-rw) + params uniform.
    pub(crate) airlight_hist_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled on-GPU airlight reduce pipeline (`airlight_reduce.wgsl`).
    /// The dehaze C5b reduction (epic #925 P4b / #1033): a single-workgroup
    /// threshold scan + masked average of the original rgb over the brightest
    /// top-0.1% dark-channel pixels → the airlight vec4, stage 2. Standalone
    /// kernel. 4-binding storage layout (hist-in + dc-in + orig-in + airlight-rw)
    /// + params uniform. Dispatched as ONE workgroup.
    pub(crate) airlight_reduce_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled NLM noise-reduction pipelines (epic #925 P3 wave 1 /
    /// #991). All four entry points share one WGSL module
    /// (`noise_reduction.wgsl` + the generated color matrices, for the Oklab
    /// round-trip); each `OnceCell` caches the pipeline for one `@compute` entry.
    /// `extract_channel`: RGBA → one Oklab channel (L/a/b) plane (2 storage).
    pub(crate) nr_extract_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `denoise_plane`: source + L guide → denoised plane, one tiled dispatch
    /// with all shift accumulators in registers (four storage buffers with exp LUT).
    pub(crate) nr_denoise_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `writeback_luma`: RGBA-src + denoised-L → RGBA-dst, a/b recomputed from
    /// src (3 storage).
    pub(crate) nr_writeback_luma_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `writeback_color`: RGBA-src + denoised-a + denoised-b → RGBA-dst, L
    /// recomputed from src (4 storage).
    pub(crate) nr_writeback_color_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `box_down` / `upsample_residual`: the native-density half-resolution
    /// chroma path (#6018), 2 and 4 storage.
    pub(crate) nr_box_down_pipeline: OnceCell<wgpu::ComputePipeline>,
    pub(crate) nr_upsample_residual_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled sharpen pipelines (epic #925 P3 wave 2 / #991). Three
    /// standalone kernels mirroring `raw_core::stages::sharpen::apply` (luma-only
    /// USM — no Oklab, so no generated color matrices).
    /// `sharpen_luma`: RGBA → luma plane (BT.2020 weights). 2 storage.
    pub(crate) sharpen_luma_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `sharpen_usm`: per-pixel luma USM scale (shadow guard + clamp) → the
    /// full-strength sharpened RGBA. 4 storage (src + luma + luma_blur + sharpened).
    pub(crate) sharpen_usm_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `sharpen_mix`: the edge-aware amount/masking blend (central-difference
    /// gradient on the luma plane). 4 storage (observed + sharpened + luma + dst).
    pub(crate) sharpen_mix_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Capture-stage refine passes (#5217): post-DCP Oklab recovery, BM3D and
    /// the chroma prefilter.
    pub(crate) post_dcp_highlight_pipeline: OnceCell<wgpu::ComputePipeline>,
    pub(crate) bm3d_pipelines: OnceCell<crate::bm3d::Pipelines>,
    pub(crate) chroma_prefilter_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled capture-sharpening pipelines (epic #925 P3 wave 2 / #991).
    /// Richardson–Lucy deconvolution on a luma plane (Rec.709 weights — raw-core's
    /// deliberate approximation), TRUE Gaussian PSF with clamp-to-edge borders.
    /// All five entry points share one WGSL module (`capture_sharpening.wgsl`).
    /// `cs_extract`: RGBA → luma plane (Rec.709). 2 storage.
    pub(crate) cs_extract_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `cs_gaussian`: separable true-Gaussian blur of a scalar plane (CPU-uploaded
    /// kernel weights, clamp-to-edge), one axis per dispatch. 3 storage
    /// (kernel + in + out). The RL inner blur — distinct from box_blur.wgsl.
    pub(crate) cs_gaussian_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `cs_ratio`: `ratio = clamp(original / max(blur_est, 1e-6), 0, 100)`, the RL
    /// divide step. 3 storage (original + blur_est + ratio).
    pub(crate) cs_ratio_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `cs_multiply`: `estimate *= blur_ratio`, the RL update step (in place to
    /// estimate). 2 storage (estimate + blur_ratio).
    pub(crate) cs_multiply_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// `cs_apply`: the highlight-faded per-channel scale `scale = y_target/y_old`,
    /// with both CPU skip-paths written as `dst = src`. 4 storage
    /// (original + estimate + src + dst).
    pub(crate) cs_apply_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled dither + quantize pipeline (`dither.wgsl`). The P4b-core
    /// TERMINAL display-output encode (#1027): f32-RGBA → packed-u8-RGB with an
    /// ordered Bayer ±0.5-LSB dither (`raw_core::view::encode::dither_and_quantize`).
    /// Standalone kernel (no Oklab / matrices). 3-binding layout (params uniform +
    /// f32-RGBA-in storage + u32-packed-out storage). Built on first use via
    /// [`GpuContext::dither_pipeline`]. Unlike every other pipeline its output is
    /// not f32, so it runs as a terminal encode, not a ping-pong chain `Pass`.
    pub(crate) dither_pipeline: OnceCell<wgpu::ComputePipeline>,
    pub(crate) dither_noise: OnceCell<wgpu::Buffer>,
    /// Lazily-compiled vectorscope-scope pipeline (`scope_vectorscope.wgsl`,
    /// #3272). Runs at the end of the view tail, before dither: a mask-weighted
    /// Rec.709 Cb/Cr histogram of the display-encoded chain buffer, into a
    /// 128×128+1 `u32` integer-atomics buffer. Standalone kernel (no Oklab /
    /// matrices). Built on first use via [`GpuContext::vectorscope_pipeline`].
    pub(crate) vectorscope_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// Lazily-compiled scope-snapshot pipeline (`scope_snapshot.wgsl`, #3251).
    /// Runs beside the vectorscope pass on the same display-encoded chain
    /// buffer: a box-mean downsample into a packed-RGB8 `u32` buffer, long
    /// edge clamped to `scope::SCOPE_SNAPSHOT_MAX_DIM`. Standalone kernel.
    /// Built on first use via [`GpuContext::scope_snapshot_pipeline`].
    pub(crate) scope_snapshot_pipeline: OnceCell<wgpu::ComputePipeline>,
    /// The dims/signature-keyed live-render resource pool (epic #925 P4b-core /
    /// #1027). Pools per-dispatch uniforms / bind groups + spatial scratch planes
    /// so a same-signature re-render allocates ZERO new GPU resources (the
    /// CLAUDE.md render-loop invariant). `RefCell` for interior mutability —
    /// `Pass::encode` only sees `&GpuContext`; ctx is `!Sync` so one render is in
    /// flight at a time. Outside a [`crate::LiveSession`] render window the pool
    /// is dormant and allocators fall back to plain creates (so stage unit tests
    /// are unaffected). See [`crate::frame_pool`].
    pub(crate) frame_pool: RefCell<FramePool>,
    bm3d_binding_cap: Cell<u32>,
}

/// Default ceiling on each BM3D patch-cache binding. Memory-constrained hosts
/// lower it per context; #5213 targets 32 MiB on iPhone.
pub const DEFAULT_BM3D_BINDING_CAP: u32 = 128 << 20;
const MIN_BM3D_BINDING_CAP: u32 = 1 << 20;

impl GpuContext {
    /// Bound the BM3D patch-spectra and filtered-group bindings to `bytes`
    /// (clamped to at least 1 MiB and to the device limit); larger images are
    /// filtered in more tiles. Takes effect on the next encode.
    pub fn set_bm3d_binding_cap(&self, bytes: u32) {
        self.bm3d_binding_cap.set(bytes.max(MIN_BM3D_BINDING_CAP));
    }

    pub fn bm3d_binding_cap(&self) -> u32 {
        self.bm3d_binding_cap
            .get()
            .min(self.device.limits().max_storage_buffer_binding_size)
    }
}

/// The device limits Maple requests: `downlevel_defaults()` as the baseline,
/// with the SIZE ceilings (texture dimension, storage-binding size, buffer size)
/// raised to whatever the adapter actually supports (#1079). The downlevel
/// defaults alone cap textures at 2048 px and storage bindings at 128 MiB — a
/// Retina-window canvas or any session past ~8.4 MP blows straight through them
/// and wgpu's validation turns it into a fatal error.
///
/// `max_storage_buffers_per_shader_stage` is deliberately NOT raised: the
/// ≤ 4-storage-buffers-per-stage ceiling is a hard project contract (the WebGPU
/// downlevel baseline shared by the Apple + web chains — epic #925), and every
/// kernel is shaped to fit it. Explicit field assignment (not
/// `using_resolution`) so that cap can't drift if wgpu adds fields.
pub(crate) fn adapter_clamped_limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
    let adapter_limits = adapter.limits();
    let mut limits = wgpu::Limits::downlevel_defaults();
    // `.max(..)` (not a plain copy) so an adapter reporting LESS than the
    // downlevel baseline still requests the baseline — identical to today's
    // behaviour on such an adapter (the device request fails either way).
    limits.max_texture_dimension_2d = limits
        .max_texture_dimension_2d
        .max(adapter_limits.max_texture_dimension_2d);
    limits.max_storage_buffer_binding_size = limits
        .max_storage_buffer_binding_size
        .max(adapter_limits.max_storage_buffer_binding_size);
    limits.max_buffer_size = limits.max_buffer_size.max(adapter_limits.max_buffer_size);
    limits
}

impl GpuContext {
    /// Async constructor shared by native (`new_blocking`) and wasm callers.
    /// Picks the default adapter (Metal on macOS, WebGPU in the browser) and
    /// requests the adapter-clamped limits ([`adapter_clamped_limits`]).
    ///
    /// Fallible (#1079): "no adapter" / "device request failed" are real
    /// conditions on user machines (headless boxes, driver resets, browsers
    /// without WebGPU), and a panic here unwinds across the `extern "C"` FFI on
    /// Apple — an abort. Hosts treat the `Err` as "fall back to the CPU path".
    pub async fn new_async() -> Result<Self, String> {
        // Windows pins the DX12 backend (#2561): the `SwapChainPanel` present
        // surface only carries a DX12 handle, and wgpu's default enumeration
        // order (Vulkan first) would otherwise hand back a Vulkan adapter whose
        // `get_capabilities` on that surface is empty — no present possible.
        // Apple and Web keep wgpu's default backend selection.
        #[cfg(target_os = "windows")]
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..Default::default()
        });
        // Android's live canvas presents through Vulkan (#4623). Keep the
        // instance and its adapter on the same native presentation backend.
        #[cfg(target_os = "android")]
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        #[cfg(not(any(target_os = "windows", target_os = "android")))]
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .ok_or_else(|| "no suitable GPU adapter".to_string())?;
        let (device, queue) = adapter
            .request_device(&Self::device_descriptor(&adapter), None)
            .await
            .map_err(|e| format!("device request failed: {e}"))?;
        Ok(Self::from_device(instance, adapter, device, queue))
    }

    /// The features and limits every Maple device is opened with. A host that
    /// opens the device itself (for example to enable Vulkan external memory,
    /// #6520) passes this to `create_device_from_hal` so the chain sees the same
    /// device either way.
    pub fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
        wgpu::DeviceDescriptor {
            label: Some("maple-gpu"),
            required_features: if cfg!(target_arch = "wasm32") {
                wgpu::Features::empty()
            } else {
                adapter.features()
                    & (wgpu::Features::SUBGROUP
                        | if cfg!(test) {
                            wgpu::Features::TIMESTAMP_QUERY
                        } else {
                            wgpu::Features::empty()
                        })
            },
            required_limits: adapter_clamped_limits(adapter),
            memory_hints: wgpu::MemoryHints::default(),
        }
    }

    /// Wraps a device the host opened with [`GpuContext::device_descriptor`]
    /// from `adapter`, which `instance` produced.
    pub fn from_device(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
    ) -> Self {
        Self {
            device: Arc::new(device),
            queue: Arc::new(queue),
            instance: Arc::new(instance),
            adapter: Arc::new(adapter),
            #[cfg(any(target_vendor = "apple", test))]
            histogram_pipeline: OnceCell::new(),
            shown_part_pipeline: OnceCell::new(),
            exposure_pipeline: OnceCell::new(),
            vibrance_pipeline: OnceCell::new(),
            white_balance_pipeline: OnceCell::new(),
            creative_dcp_pipeline: OnceCell::new(),
            scene_tone_controls_pipeline: OnceCell::new(),
            vignette_pipeline: OnceCell::new(),
            local_adjustments_pipeline: OnceCell::new(),
            grain_pipeline: OnceCell::new(),
            color_grade_pipeline: OnceCell::new(),
            hsl_pipeline: OnceCell::new(),
            color_curves_pipeline: OnceCell::new(),
            scene_tone_sh_pipeline: OnceCell::new(),
            display_encode_pipeline: OnceCell::new(),
            p3_auto_split_pipeline: OnceCell::new(),
            p3_auto_restore_pipeline: OnceCell::new(),
            gamma_look_pipeline: OnceCell::new(),
            richness_pipeline: OnceCell::new(),
            srgb_gamma_pipeline: OnceCell::new(),
            saturation_pipeline: OnceCell::new(),
            defringe_pipeline: OnceCell::new(),
            local_spatial_blend_pipeline: OnceCell::new(),
            auto_profile_curve_pipeline: OnceCell::new(),
            agx_pipeline: OnceCell::new(),
            portra_agx_pipeline: OnceCell::new(),
            residual_lut_pipeline: OnceCell::new(),
            film_lut_pipeline: OnceCell::new(),
            tone_curves_pipeline: OnceCell::new(),
            display_tone_curve_pipeline: OnceCell::new(),
            box_blur_pipeline: OnceCell::new(),
            guided_luma_pipeline: OnceCell::new(),
            guided_ab_pipeline: OnceCell::new(),
            guided_combine_pipeline: OnceCell::new(),
            dehaze_min_pipeline: OnceCell::new(),
            dehaze_products_pipeline: OnceCell::new(),
            box_blur_vec2_pipeline: OnceCell::new(),
            dehaze_guided_ab_pipeline: OnceCell::new(),
            dehaze_sky_mask_pipeline: OnceCell::new(),
            dehaze_recover_pipeline: OnceCell::new(),
            dehaze_downsample_pipeline: OnceCell::new(),
            airlight_hist_pipeline: OnceCell::new(),
            airlight_reduce_pipeline: OnceCell::new(),
            nr_extract_pipeline: OnceCell::new(),
            nr_denoise_pipeline: OnceCell::new(),
            nr_writeback_luma_pipeline: OnceCell::new(),
            nr_writeback_color_pipeline: OnceCell::new(),
            nr_box_down_pipeline: OnceCell::new(),
            nr_upsample_residual_pipeline: OnceCell::new(),
            sharpen_luma_pipeline: OnceCell::new(),
            sharpen_usm_pipeline: OnceCell::new(),
            sharpen_mix_pipeline: OnceCell::new(),
            post_dcp_highlight_pipeline: OnceCell::new(),
            bm3d_pipelines: OnceCell::new(),
            chroma_prefilter_pipeline: OnceCell::new(),
            cs_extract_pipeline: OnceCell::new(),
            cs_gaussian_pipeline: OnceCell::new(),
            cs_ratio_pipeline: OnceCell::new(),
            cs_multiply_pipeline: OnceCell::new(),
            cs_apply_pipeline: OnceCell::new(),
            dither_pipeline: OnceCell::new(),
            dither_noise: OnceCell::new(),
            vectorscope_pipeline: OnceCell::new(),
            scope_snapshot_pipeline: OnceCell::new(),
            frame_pool: RefCell::new(FramePool::default()),
            bm3d_binding_cap: Cell::new(DEFAULT_BM3D_BINDING_CAP),
        }
    }

    /// Native blocking constructor (drives the adapter/device request via
    /// pollster). Not compiled for wasm, which awaits [`GpuContext::new_async`].
    /// Fallible like [`GpuContext::new_async`]; tests `.expect(..)` it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_blocking() -> Result<Self, String> {
        pollster::block_on(Self::new_async())
    }
}
