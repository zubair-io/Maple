//! `render_bytes_gpu` — the GPU-resident web live-render entry (epic #925,
//! P4b-web / #1029).
//!
//! The WASM counterpart of [`crate::render_bytes`]: decodes a RAW from bytes and
//! produces the SAME u8 RGB display surface, but routes the creative stage, the
//! scene-linear sliders, the view tail and the dither through the merged wgpu+WGSL chain ([`raw_gpu::LiveSession`])
//! instead of `raw-core`'s CPU pipeline. Gated behind `raw-wasm`'s `gpu` feature
//! (off by default; the CPU `render_bytes` + WebGL2 paths remain the fallback —
//! deletion is P5).
//!
//! Unlike the CPU path, the GPU develop is VIEWPORT-SIZED (#1080): the caller
//! passes a `max_long_edge` target (real pixels) and the prefix develop fits the
//! image to it via raw-core's sized chain — full sensor res would exceed the
//! device texture cap on 100 MP frames AND materialize ~2.8 GB of transient f32
//! inside wasm32's permanently-grown heap. No target ⇒ the
//! [`DEFAULT_TARGET_LONG_EDGE`] (2048) cap.
//!
//! ## The decode boundary: the capture decode (#5379)
//!
//! The upload is raw-core's capture decode (docs/pipeline.md § "The capture
//! decode"), left in sensor framing: the RAW developed through the capture
//! stages (retouch, chroma pre-filter, BM3D, capture sharpening) into the fixed
//! as-shot Rec.2020 basis, with no white balance, camera profile, Oklab recovery
//! or exposure gain applied. It is decoded from a STRIPPED model: the stages the
//! GPU chain re-runs (tone / vibrance / … / sharpen / nr) are pinned to their
//! no-op defaults and white balance to the as-shot sentinel, while the upstream
//! fields (`highlight_recovery`, `capture_sharpening`, `profile`, the
//! `auto_exposure` MODE, …) keep the real model's values. The decode also returns
//! its creative stage, which the GPU chain runs in place of the white-balance
//! pass with the real model's white balance; every other slider runs as before.
//! `capture_sharpening` is baked in the capture, so the GPU chain gets
//! `capture_sharpening: None`.
//!
//! ## auto-exposure decision (the one wholesale-parity risk)
//!
//! [`crate::render_bytes`] forces `auto_exposure: Off` when Auto Profile WILL fit
//! (the `auto_will_fit` probe — a cache hit or an extractable embedded JPEG), so
//! the fitted tail owns the scene→JPEG brightness mapping (#871). The stripped
//! prefix MUST honour the SAME effective AE mode, or brightness diverges
//! wholesale. We mirror the probe exactly ([`auto_will_fit`]) rather than using
//! the fit RESULT, which diverges in the degenerate "extractable preview but the
//! fit returns None" case.

// The decode-boundary + GPU-chain CORE and its helpers are platform-neutral
// (they run on Metal too) and are exercised by the native host parity test, so
// they compile for `wasm32` OR `test`. The `#[wasm_bindgen] async` entry
// (`render_bytes_gpu`) is wasm-only — its macro expansion references
// `wasm_bindgen_futures`, a wasm-only dep.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use raw_core::gpu_host::capture::{develop_capture_prefix_rgba, CapturePrefix};
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use raw_core::gpu_host::model::prefix_matches;
#[cfg(test)]
pub(crate) use raw_core::gpu_host::prepare::fit_profile_artifacts_with_status;
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use raw_core::gpu_host::prepare::{auto_will_fit, chain_inputs_with_status};
#[cfg(any(target_arch = "wasm32", test))]
use raw_core::xmp::AdjustmentModel;
#[cfg(any(target_arch = "wasm32", test))]
use raw_gpu::{GpuContext, LiveSession};

#[cfg(target_arch = "wasm32")]
use crate::MapleRender;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// Default long-edge cap for the GPU live develop when the JS caller passes no
/// viewport target (#1080). Equal to `wgpu::Limits::downlevel_defaults()`'s
/// `max_texture_dimension_2d` — the baseline every adapter meets, and the floor
/// of the adapter-clamped limits [`GpuContext::new_async`] requests (#1079) —
/// so the no-target path can never configure an over-limit canvas surface, and
/// its storage upload (`2048² × 16 B/px ≈ 67 MB`) stays well inside the
/// downlevel 128 MiB storage-binding cap. Before #1080 this path developed at
/// FULL sensor resolution: a 100 MP frame is ~5.7× this cap (browser validation
/// error → black canvas) and ~2.8 GB of transient f32 inside wasm32's 4 GiB
/// heap (wasm memory growth is permanent).
///
/// Defined in `cpu_budget` (an always-compiled module) since #2661: the CPU
/// fallback for the same unsized requests shares it, so a GPU-adapter failure
/// re-renders the SAME develop the GPU call would have produced.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use crate::cpu_budget::DEFAULT_TARGET_LONG_EDGE;

/// Normalize the JS-side `max_long_edge` request: `None` (the legacy no-arg
/// call shape) and `0` (a degenerate viewport measurement) both fall back to
/// [`DEFAULT_TARGET_LONG_EDGE`]. Pure — the device clamp lives in
/// [`effective_target_long_edge`].
#[cfg(any(target_arch = "wasm32", test))]
fn normalize_target_long_edge(requested: Option<u32>) -> u32 {
    match requested {
        Some(0) | None => DEFAULT_TARGET_LONG_EDGE,
        Some(v) => v,
    }
}

/// The long-edge cap the sized develop actually uses: the normalized request,
/// clamped to the device's `max_texture_dimension_2d` so the canvas surface a
/// [`crate::web_live_session::WebLiveSession`] configures at the developed dims
/// can never exceed what THIS device accepts. The context requests
/// adapter-clamped limits (#1079 — the downlevel 2048 baseline raised to
/// whatever the adapter supports), so the clamp follows the REAL device cap;
/// the two compose: #1079 makes a genuinely-oversize request FAIL CLEANLY, this
/// keeps the web path from producing one at all.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn effective_target_long_edge(requested: Option<u32>, ctx: &GpuContext) -> u32 {
    normalize_target_long_edge(requested).min(ctx.device.limits().max_texture_dimension_2d.max(1))
}

#[cfg(test)]
use raw_core::gpu_host::model::stripped_prefix_model;

/// Select the display-encode `target_primaries` (`display_encode.wgsl`: 0 = sRGB,
/// 1 = Display P3) that MATCHES the canvas colour-space tag the present surface
/// actually achieved (#1913). The web live present retags the canvas `display-p3`
/// when the browser supports it and falls back to `srgb` otherwise; encoding under
/// the wrong primaries makes the browser reinterpret the pixels in a wider/narrower
/// gamut (the over-saturation bug this fixes). Any non-`display-p3` tag (`srgb`,
/// `unknown`) encodes sRGB, the legacy-safe default `build_full_chain_inputs` uses
/// for the u8-readback path.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn target_primaries_for_color_space(color_space: &str) -> u32 {
    if color_space == "display-p3" {
        1
    } else {
        0
    }
}

/// Clamp `WebLiveSession::open`'s `target_color_space` parameter to the two
/// wire values the retag path
/// (`raw_gpu::present_web_colorspace::retag_color_space_context`) actually
/// understands (#3191, Copilot review). The value crosses the JS→WASM
/// boundary as a plain string — `None` (the pre-#3191 call shape), any value
/// other than `"display-p3"` / `"srgb"` (a stale caller, a typo, a future TS
/// enum member this build doesn't know about), and a corrupt/hand-edited
/// `localStorage` value that slipped past `CanvasColorSpacePref`'s own guard
/// all land here — every one of them falls back to the historical
/// `"display-p3"` default rather than reaching `js_sys::Reflect::set` with an
/// arbitrary string (which would just make `configure()` throw and silently
/// degrade to `"srgb"` downstream anyway, but failing closed at the Rust
/// boundary is cheaper and clearer than relying on that JS-side degradation).
/// Lives here (not in `web_live_session.rs`, which is wasm32-gated) so this
/// pure selector's tests run in the default host test build, same reasoning
/// as [`target_primaries_for_color_space`] above.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn resolve_target_color_space(requested: Option<&str>) -> &str {
    match requested {
        Some("srgb") => "srgb",
        Some("display-p3") | None | Some(_) => "display-p3",
    }
}

/// Build the `AdjustmentModel` for `WebLiveSession::render_with_params` from a
/// flat 20-scalar parameter slice (#4736), starting from default kept-prefix
/// fields with `sharpen_amount` and `nr_color` zeroed to match the stripped prefix.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn model_from_live_params(params: &[f32]) -> Result<AdjustmentModel, String> {
    if params.len() < 19 {
        return Err(
            "render_with_params: params slice too short (expected at least 19 elements)"
                .to_string(),
        );
    }
    Ok(AdjustmentModel {
        exposure: params[0],
        brightness: params[1],
        contrast: params[2],
        highlights: params[3],
        shadows: params[4],
        whites: params[5],
        blacks: params[6],
        vibrance: params[7],
        saturation: params[8],
        temperature: params[9],
        tint: params[10],
        temperature_seen: true,
        tint_seen: true,
        clarity: params[11],
        texture: params[12],
        dehaze: params[13],
        vignette_amount: params[14],
        vignette_feather: params[15],
        grain_amount: params[16],
        grain_size: params[17],
        grain_roughness: params[18],
        // Older workers can still send the original 19 lanes.
        richness: params.get(19).copied().unwrap_or_default(),
        sharpen_amount: 0.0,
        nr_color: 0.0,
        ..AdjustmentModel::default()
    })
}

/// Infer the `auto_will_fit` probe outcome from a freshly-developed `prefix_model`
/// when `model` used `Profile::Auto` with `AutoExposureMode::On` (#4736).
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn inferred_auto_will_fit(
    model: &AdjustmentModel,
    prefix_model: &AdjustmentModel,
) -> Option<bool> {
    use raw_core::types::adjustment::{AutoExposureMode, Profile};
    (model.profile == Profile::Auto && model.auto_exposure != AutoExposureMode::Off)
        .then_some(prefix_model.auto_exposure == AutoExposureMode::Off)
}

/// Whether `model`'s kept-prefix fields match `prefix_model`, consulting and
/// populating `auto_will_fit_cache` at most once so preview-less Auto images
/// never re-probe `raw` on scalar slider ticks (#4736).
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn session_prefix_matches(
    model: &AdjustmentModel,
    prefix_model: &AdjustmentModel,
    raw: &[u8],
    ext: &str,
    auto_will_fit_cache: &mut Option<bool>,
) -> bool {
    use raw_core::types::adjustment::{AutoExposureMode, Profile};
    if !prefix_matches(model, prefix_model, prefix_model.auto_exposure) {
        return false;
    }
    let ae_mode = if model.profile != Profile::Auto || model.auto_exposure == AutoExposureMode::Off
    {
        model.auto_exposure
    } else if *auto_will_fit_cache.get_or_insert_with(|| auto_will_fit(model, raw, ext)) {
        AutoExposureMode::Off
    } else {
        AutoExposureMode::On
    };
    ae_mode == prefix_model.auto_exposure
}

#[cfg(test)]
mod primaries_tests {
    /// #1913: the live present's display-encode primaries must match the canvas
    /// colour-space tag the surface achieved.
    #[test]
    fn target_primaries_matches_canvas_color_space() {
        use super::target_primaries_for_color_space as select;
        assert_eq!(select("display-p3"), 1);
        assert_eq!(select("srgb"), 0);
        assert_eq!(select("unknown"), 0);
        assert_eq!(select(""), 0);
    }

    #[test]
    fn resolve_target_color_space_accepts_the_two_known_wire_values() {
        use super::resolve_target_color_space as resolve;
        assert_eq!(resolve(Some("display-p3")), "display-p3");
        assert_eq!(resolve(Some("srgb")), "srgb");
    }

    #[test]
    fn resolve_target_color_space_falls_back_to_display_p3_on_absence_or_garbage() {
        use super::resolve_target_color_space as resolve;
        assert_eq!(resolve(None), "display-p3");
        assert_eq!(resolve(Some("")), "display-p3");
        assert_eq!(resolve(Some("P3")), "display-p3");
        assert_eq!(resolve(Some("adobe-rgb")), "display-p3");
    }

    /// #4736: `render_with_params` must build its `AdjustmentModel` from default
    /// kept-prefix fields (not by cloning a stale `self.prefix_model`) and
    /// detect when the session's uploaded prefix was non-default, while caching
    /// `auto_will_fit` so preview-less Auto ticks never re-probe `raw`.
    #[test]
    fn set_then_revert_prefix_redevelops_on_render_with_params() {
        use raw_core::types::{
            adjustment::AutoExposureMode,
            local_adjustment::Point2,
            retouch::{RetouchKind, RetouchSpot},
        };
        use raw_core::xmp::{HighlightRecoveryMode, Profile};

        assert!(super::model_from_live_params(&[0.0; 18]).is_err());
        let params = [
            0.5, 1.0, 10.0, -15.0, 20.0, 5.0, -5.0, 12.0, 8.0, 5200.0, 4.0, 15.0, 10.0, 5.0, -10.0,
            50.0, 0.0, 25.0, 50.0, -37.0,
        ];
        let old = super::model_from_live_params(&params[..19]).expect("legacy params valid");
        assert_eq!(old.richness, 0.0);
        let rev = super::model_from_live_params(&params).expect("20 params valid");
        assert_eq!(rev.richness, -37.0);
        assert_eq!(
            (rev.exposure, rev.temperature, rev.tint),
            (0.5, 5200.0, 4.0)
        );
        assert!(rev.temperature_seen && rev.tint_seen);
        assert_eq!((rev.sharpen_amount, rev.nr_color), (0.0, 0.0));
        assert_eq!(
            rev.highlight_recovery,
            HighlightRecoveryMode::ChromaticAdaptation
        );
        assert_eq!(rev.profile, Profile::Auto);
        assert!(rev.retouch_spots.is_empty());

        let spot = RetouchSpot {
            kind: RetouchKind::Clone,
            center: Point2 { x: 0.25, y: 0.25 },
            source: Point2 { x: 0.75, y: 0.75 },
            radius: 0.15,
            feather: 0.5,
            opacity: 1.0,
        };
        let edited = super::AdjustmentModel {
            highlight_recovery: HighlightRecoveryMode::Off,
            profile: Profile::Neutral,
            retouch_spots: vec![spot],
            ..rev.clone()
        };
        let mut prefix = super::stripped_prefix_model(&edited, AutoExposureMode::On);
        let mut auto_fits = super::inferred_auto_will_fit(&edited, &prefix);
        assert_eq!(auto_fits, None);
        assert!(!super::session_prefix_matches(
            &rev,
            &prefix,
            &[],
            "dng",
            &mut auto_fits
        ));

        prefix = super::stripped_prefix_model(&rev, AutoExposureMode::On);
        auto_fits = super::inferred_auto_will_fit(&rev, &prefix);
        assert_eq!(auto_fits, Some(false));

        let mut next_params = params;
        next_params[0] = 1.25;
        let next_model = super::model_from_live_params(&next_params).expect("next params");
        assert!(super::session_prefix_matches(
            &next_model,
            &prefix,
            &[],
            "dng",
            &mut auto_fits
        ));

        let fitted = super::stripped_prefix_model(&rev, AutoExposureMode::Off);
        assert_eq!(super::inferred_auto_will_fit(&rev, &fitted), Some(true));
        assert!(!super::session_prefix_matches(
            &next_model,
            &fitted,
            &[],
            "dng",
            &mut auto_fits
        ));
    }
}

/// The decode-boundary + GPU-chain CORE, factored out of [`render_bytes_gpu`] so
/// a NATIVE (Metal) host test can drive the exact same plumbing the wasm entry
/// runs — `render_bytes_gpu` is `#[wasm_bindgen]` (wasm-only), but everything
/// below the `async` boundary is platform-neutral (`GpuContext::new_async` +
/// `LiveSession::render_async` run on Metal too). Takes the ALREADY-decoded
/// `raw_img` + the parsed `model` (with the fresh-open WB substitution applied by
/// the caller) and returns the EXIF-oriented `(w, h, u8 RGB)` surface — the same
/// bytes `render_from_raw_with_quality_and_source` produces, but via the GPU.
///
/// `raw` / `ext` are the original RAW bytes + extension, needed for the
/// `auto_will_fit` probe and the Auto Profile fit (which read the embedded JPEG).
///
/// This is the ONE-SHOT u8-readback path (the W1 parity gate + the gpu-off-bundle
/// fallback). The persistent zero-readback path
/// ([`crate::web_live_session::WebLiveSession`]) reuses the SAME
/// [`develop_capture_prefix_rgba`] / [`chain_inputs_with_status`] helpers but uploads once
/// and presents to a surface instead of reading back.
///
/// `max_long_edge` (#1080): optional viewport target from the JS caller, in real
/// (backing-store) pixels. The develop is fit to it (aspect preserved, never
/// upscaled), so the returned surface is viewport-sized, not full sensor res.
/// `None`/`0` → [`DEFAULT_TARGET_LONG_EDGE`]; either way the target is clamped to
/// the device's texture cap via [`effective_target_long_edge`].
#[cfg(test)]
async fn render_gpu_core(
    raw_img: &raw_core::image::RawImage,
    raw: &[u8],
    ext: &str,
    model: &AdjustmentModel,
    max_long_edge: Option<u32>,
) -> Result<(u32, u32, Vec<u8>), String> {
    render_gpu_core_with_status(raw_img, raw, ext, model, max_long_edge)
        .await
        .map(|(w, h, bytes, _)| (w, h, bytes))
}

#[cfg(any(target_arch = "wasm32", test))]
async fn render_gpu_core_with_status(
    raw_img: &raw_core::image::RawImage,
    raw: &[u8],
    ext: &str,
    model: &AdjustmentModel,
    max_long_edge: Option<u32>,
) -> Result<
    (
        u32,
        u32,
        Vec<u8>,
        Option<raw_core::view::auto_profile::AutoFitOutcome>,
    ),
    String,
> {
    // Context FIRST: the effective develop target clamps to this device's
    // texture cap, so the device must exist before the sized develop runs.
    // Fallible (#1079): no adapter / device surfaces as an Err so the worker
    // falls back to the CPU `render_bytes` path instead of trapping.
    let ctx = GpuContext::new_async()
        .await
        .map_err(|e| format!("render_bytes_gpu: {e}"))?;
    let target = effective_target_long_edge(max_long_edge, &ctx);

    let prefix = develop_capture_prefix_rgba(raw_img, raw, ext, model, target)?;
    let (rgba, w, h) = (&prefix.rgba, prefix.width, prefix.height);
    // Film looks are session-resident; one-shot renders have no uploaded LUT.
    let (mut inputs, auto_fit) = chain_inputs_with_status(
        raw_img,
        raw,
        ext,
        model,
        target,
        None,
        0,
        prefix.whites_anchor_ev,
    );
    prefix.creative.apply(model, &mut inputs)?;
    inputs.nr_sampling_scale = prefix.nr_sampling_scale;

    // Upload ONCE, run the gated live chain + the WGSL terminal dither, read the
    // u8 RGB surface back. wasm has no blocking poll, so we await the async core.
    // Every GPU step is fallible (#1079): dims past the device's limits, a failed
    // readback — each surfaces as an Err for the same CPU fallback.
    let session =
        LiveSession::new(&ctx, rgba, w, h).map_err(|e| format!("render_bytes_gpu: {e}"))?;
    let rgb = session
        .render_async(&ctx, &inputs, None)
        .await
        .map_err(|e| format!("render_bytes_gpu: {e}"))?
        .ok_or_else(|| "render_bytes_gpu: live chain returned no buffer".to_string())?;

    // EXIF-orient the u8 surface last, exactly as `render_bytes` does (the GPU
    // chain is orientation-agnostic; the develop buffer is in sensor framing).
    let (w, h, rgb) = raw_core::image::apply_orientation(&rgb, w, h, raw_img.orientation);
    Ok((w, h, rgb, auto_fit))
}

/// Render a RAW from bytes to a u8 RGB display surface via the GPU live chain
/// (epic #925, P4b-web / #1029) — the GPU-resident counterpart of
/// [`crate::render_bytes`], returning the SAME [`MapleRender`] shape.
///
/// Pipeline: decode → the capture decode of the STRIPPED prefix (the fixed
/// as-shot basis plus its creative stage, #5379) → fit the Auto Profile
/// curve + residual LUT → upload to a [`LiveSession`] → drive the gated live
/// chain (the creative stage in place of white balance) + the WGSL terminal
/// dither (async; wasm uses `GpuContext::new_async` +
/// `LiveSession::render_async`) → EXIF-orient → u8 RGB.
///
/// The fresh-open WB substitution + as-shot derivation match `render_bytes`
/// byte-for-byte, so the GPU path renders a brand-new import at the camera's
/// As-Shot WB (not the 6500K default), exactly like the CPU path.
///
/// `xmp` is optional XMP sidecar content (a UTF-8 string, not a path). `ext` is a
/// lowercase extension (`"dng"`, `"cr2"`, …) for format disambiguation.
///
/// `max_long_edge` (#1080): the caller's viewport target in REAL (backing-store)
/// pixels — the develop fits the image to it (long-edge fit, aspect preserved,
/// never upscaled) so a 100 MP frame no longer materializes ~2.8 GB of transient
/// f32 in the wasm heap or exceeds the texture cap. ADDITIVE: omitting it
/// (`undefined`/`null` from JS — the pre-#1080 call shape) or passing `0` caps
/// the long edge at [`DEFAULT_TARGET_LONG_EDGE`] (2048, the downlevel WebGPU
/// texture baseline) instead of restoring the old full-res behavior; explicit
/// values are clamped to the device's actual texture cap. The returned
/// [`MapleRender`] carries the sized buffer in `width`/`height` and the NATIVE
/// oriented dims in `full_width`/`full_height` (`native_render_dims` — the same
/// contract as `render_bytes_sized`, #1101), so the editor keeps its fit/100%
/// zoom math.
///
/// wasm-only: the `async` `#[wasm_bindgen]` export references `wasm_bindgen_futures`
/// (a wasm-only dep) and presents to WebGPU. The native host parity test
/// (`gpu_render/tests.rs`) drives [`render_gpu_core`] directly instead.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub async fn render_bytes_gpu(
    raw: Vec<u8>,
    ext: String,
    xmp: Option<String>,
    max_long_edge: Option<u32>,
) -> Result<MapleRender, JsError> {
    let raw_img =
        raw_core::decode::decode_bytes(&raw, &ext).map_err(|e| JsError::new(&e.to_string()))?;

    // Same display-only as-shot estimate as the CPU cold-open path (#1892).
    let ((as_shot_temperature, as_shot_tint), camera_support) =
        crate::open_metadata::assess(&raw_img);
    let model = crate::mask_registry::parse_model(xmp.as_deref())
        .map_err(|e| JsError::new(&e.to_string()))?;
    // One-shot output has no first frame to protect: name-only Auto resolves here (#4669).
    let model = raw_core::stages::imported_auto_wb::resolve(
        &raw_img,
        &model,
        raw_core::CancelToken::never(),
    )
    .map_err(|e| JsError::new(&e.to_string()))?;

    let (ow, oh, oriented, auto_fit) =
        render_gpu_core_with_status(&raw_img, &raw, &ext, &model, max_long_edge)
            .await
            .map_err(|e| JsError::new(&e))?;

    // Preserve native oriented dims for fit/100% zoom on viewport-sized output.
    let (full_w, full_h) = raw_core::pipeline::native_render_dims(&raw_img);

    Ok(MapleRender::new(
        ow,
        oh,
        full_w,
        full_h,
        oriented,
        as_shot_temperature,
        as_shot_tint,
        raw_img.has_lens_corrections(), // #3182
        raw_img.lens_correction_ca_inert(),
        camera_support,
        crate::lens_profile::metadata(&raw_img, &model),
        auto_fit,
    ))
}

// Native-host tests drive the shared decode/GPU core; browser-only presentation
// requires separate qualification. Legacy fixture-gated cases may skip locally.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gpu_render/tests.rs"]
mod tests;
// The f32/present zero-alloc gate, split out for the 600-LOC budget.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gpu_render/tests_zero_alloc.rs"]
pub(crate) mod tests_zero_alloc;
// The #1080 viewport-sized develop gates live in their own file (600-LOC file
// budget); they reuse `tests::{synthetic_dng_path, gpu_available, cpu_reference}`
// (pub(super) there).
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gpu_render/tests_sizing.rs"]
mod tests_sizing;
// Film tests exercise the platform-neutral inputs used by WebLiveSession.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gpu_render/tests_film.rs"]
mod tests_film;
// Bitmap-mask raster plumbing gate (#3300) — same host-side split as
// `tests_film`: proves a raster registered via `mask_registry` reaches the
// `FullChainInputs` the live chain binds.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gpu_render/tests_mask_raster.rs"]
mod tests_mask_raster;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gpu_render/tests_sharpen.rs"]
mod tests_sharpen;
// The capture-first live-vs-refine gate and white-balance tick (#5379).
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gpu_render/tests_capture.rs"]
mod tests_capture;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gpu_render/tests_imported_wb.rs"]
mod tests_imported_wb;
