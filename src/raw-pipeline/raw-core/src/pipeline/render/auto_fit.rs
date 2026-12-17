//! Auto Profile fit entry points — develop a RAW through the PINNED fit
//! prefix, then fit the #550 curve (and, for #924, the per-image residual LUT)
//! for GPU hosts that bake them into a 3D LUT, plus the CPU render path's
//! Auto stage orchestration (#1085).
//!
//! ## The #1085 invariant — the fit develop is pinned to the default model
//!
//! Every fit (curve + residual, CPU render path + GPU host entries) samples a
//! buffer developed under [`fit_develop_model_for`] — the default model with
//! `auto_exposure: Off` (#550/#871), the embedded preview's lens vignetting
//! (#5791) and the caller's `profile` — NEVER the live edit model. The fit is
//! therefore a pure function of the RAW (at a given develop quality/size):
//! the RAW-identity `auto_profile::cache` key is correct by construction,
//! renders can't depend on cache state or fit order, and a cold fit under an
//! edited model can no longer learn (and partially cancel) the user's edits.

use crate::cancel::CancelToken;
use crate::error::Result;
use crate::image::{ColorSpace, Image, RawImage};
use crate::pipeline::develop::develop_scene_linear_from_raw_with_quality_cancellable;
use crate::pipeline::develop_sized::develop_scene_linear_sized_from_raw_with_quality_cancellable;
use crate::pipeline::{stage, RenderQuality};
use crate::stages::{color_grade, grain};
use crate::types::adjustment::Profile;
use crate::view::auto_profile::apply_pipeline::render_curve;
use crate::view::auto_profile::cache::{CacheKey, FitOrigin};
use crate::view::auto_profile::curve::ProfileCurve;
use crate::view::auto_profile::lut::ColorLut;
use crate::view::auto_profile::preview::ExtractedPreview;
use crate::view::auto_profile::AutoFitOutcome;
use crate::view::{agx, auto_profile, encode};
use crate::xmp::AdjustmentModel;

#[cfg(doc)]
use super::auto_fit_model::fit_develop_model_for;
use super::auto_fit_model::{
    downsample_preview_for_fit, fit_model_and_preview, uses_pinned_fit_pixels,
};
use super::RawInput;

/// Develop a RAW through the EXACT (pinned) Auto Profile fit prefix and return
/// the `DisplayEncodedSrgb` buffer the curve / residual LUT fits sample
/// against:
///   * the pinned fit model `auto_model` from [`fit_develop_model_for`] —
///     default model, AE Off, the preview's lens vignetting (#1085, #5791);
///   * the shared scene-linear develop chain (early-downsampled when
///     `max_long_edge` is `Some`, mirroring the sized render entry — the GPU
///     fit entries pass `None` for the full-size develop);
///   * the render's display tail up to the Auto Profile stage, every stage
///     fed the PINNED model's fields: `agx` with the pinned `contrast` (= the
///     default `0.0`, NOT the caller's — pre-#1085 the caller's contrast
///     leaked into the fit here), `split_tone` (#1111) and `grain` (#1110) at
///     their defaults (both identity short-circuits — present so the prefix
///     stays stage-for-stage the render chain even if defaults ever change),
///     then `rec2020→srgb` primaries, then `srgb` gamma encode. The fit lives
///     in `DisplayEncodedSrgb` — the buffer state on return.
///
/// Shared by every fit entry in this module so the fit inputs can never drift
/// from each other — one pinned prefix, CPU and GPU alike. It is the chain
/// `render_display_from_raw` runs for a default-model caller, stage for stage
/// — which is what lets `run_auto_profile_stage` treat that caller's render
/// buffer AS the fit buffer without a second develop.
pub(super) fn develop_display_for_auto_fit(
    raw: &RawImage,
    auto_model: &AdjustmentModel,
    quality: RenderQuality,
    max_long_edge: Option<u32>,
) -> Result<Image> {
    develop_display_for_auto_fit_cancellable(
        raw,
        auto_model,
        quality,
        max_long_edge,
        CancelToken::never(),
    )
}

pub(super) fn develop_display_for_auto_fit_cancellable(
    raw: &RawImage,
    auto_model: &AdjustmentModel,
    quality: RenderQuality,
    max_long_edge: Option<u32>,
    cancel: CancelToken<'_>,
) -> Result<Image> {
    let mut scene = match max_long_edge {
        Some(mle) => develop_scene_linear_sized_from_raw_with_quality_cancellable(
            raw, auto_model, quality, mle, cancel,
        )?,
        None => develop_scene_linear_from_raw_with_quality_cancellable(
            raw, auto_model, quality, cancel,
        )?,
    };
    cancel.check()?;
    stage("agx", || {
        agx::apply(&mut scene, auto_model.contrast, auto_model.whites)
    });
    stage("color_grade", || {
        color_grade::apply_model(&mut scene, auto_model)
    });
    stage("grain", || {
        grain::apply(
            &mut scene,
            auto_model.grain_amount,
            auto_model.grain_size,
            auto_model.grain_roughness,
        )
    });
    stage("rec2020_to_srgb", || encode::rec2020_to_srgb(&mut scene));
    stage("srgb_gamma_encode", || {
        encode::srgb_gamma_encode(&mut scene)
    });
    scene.assert_space(ColorSpace::DisplayEncodedSrgb);
    Ok(scene)
}

/// Proxy long edge the standalone fit develops at — for EVERY sensor (#3510;
/// originally #1647 M2 for the >50 MP class only). The fit needs only the
/// joint tone distribution of (developed RAW, embedded JPEG), and the ACR
/// solver walks the pair set several times single-threaded: against a full
/// 24–30 MP embedded JPEG that is 10–22 s per cold open on M4 (5D IV 22.4 s,
/// Leica M10 10.9 s), against this ~1.5 MP proxy ~1 s — the cost that made
/// every Apple cold open's fit-to-window frame take "several seconds". The
/// proxy was already parity-gated on `baseline_auto` ΔE for the large-sensor
/// class; #3510 re-measured it across every fixture before widening it.
/// The JPEG is downsampled to match (`downsample_preview_for_fit`) so source
/// bins ≥ target.
const AUTO_FIT_PROXY_LE: u32 = 1536;

/// `max_long_edge` for the standalone fit develop: the proxy edge, or the
/// embedded preview's own long edge when that is smaller (a body whose
/// embedded JPEG is only 960 px, say, fits at 960).
fn auto_fit_max_long_edge(preview: &ExtractedPreview) -> u32 {
    let preview_le = preview.image.width().max(preview.image.height());
    preview_le.min(AUTO_FIT_PROXY_LE)
}

/// Long edge a render's own Auto fit develops at once its develop is larger
/// than this (#6279): a full-size export fits here instead of on a second
/// develop at its own size. The standalone fit the live views use stays at
/// [`AUTO_FIT_PROXY_LE`].
const AUTO_FIT_EXPORT_LE: u32 = 3072;

/// `max_long_edge` for the export-size fit develop: [`AUTO_FIT_EXPORT_LE`],
/// or the embedded preview's own long edge when that is smaller.
fn auto_fit_export_long_edge(preview: &ExtractedPreview) -> u32 {
    let preview_le = preview.image.width().max(preview.image.height());
    preview_le.min(AUTO_FIT_EXPORT_LE)
}

/// Whether a render at `max_long_edge` takes the export-size fit instead of
/// fitting at its own size: its develop is larger than
/// [`AUTO_FIT_EXPORT_LE`]. The fit only compares against the embedded
/// preview, so a full-size export fits at that size rather than paying for
/// a second develop at its own.
pub(super) fn render_fits_at_export_size(
    raw: &RawImage,
    quality: RenderQuality,
    max_long_edge: Option<u32>,
) -> bool {
    develop_exceeds_export_size(uncapped_develop_edge(raw, quality), max_long_edge)
}

/// The long edge a develop of `raw` at `quality` comes out at with no cap:
/// the default-cropped frame, halved for a Preview-quality Bayer develop.
fn uncapped_develop_edge(raw: &RawImage, quality: RenderQuality) -> u32 {
    let (frame_w, frame_h) = crate::pipeline::native_render_dims(raw);
    frame_w.max(frame_h) / crate::pipeline::develop::effective_quality_divisor(quality, raw.cfa)
}

fn develop_exceeds_export_size(uncapped_edge: u32, max_long_edge: Option<u32>) -> bool {
    // The sized develop never upscales.
    let develop_edge = max_long_edge.map_or(uncapped_edge, |cap| cap.min(uncapped_edge));
    develop_edge > AUTO_FIT_EXPORT_LE
}

/// The [`FitOrigin`] a render at `max_long_edge` fits under (#3233 /
/// #3235). A render no larger than [`AUTO_FIT_EXPORT_LE`] fits from the
/// scene it is rendering (or a side develop at the same size) and keys on
/// its own cap; a larger one shares the export-size fit
/// ([`render_fits_at_export_size`]).
pub fn render_fit_origin(
    raw: &RawImage,
    quality: RenderQuality,
    max_long_edge: Option<u32>,
) -> FitOrigin {
    fit_origin_for(
        raw.width.max(raw.height),
        uncapped_develop_edge(raw, quality),
        max_long_edge,
    )
}

fn fit_origin_for(
    sensor_long_edge: u32,
    uncapped_edge: u32,
    max_long_edge: Option<u32>,
) -> FitOrigin {
    if develop_exceeds_export_size(uncapped_edge, max_long_edge) {
        return FitOrigin::ExportSize;
    }
    // A cap at or above the sensor's long edge IS the native develop.
    FitOrigin::Render(max_long_edge.filter(|&cap| cap < sensor_long_edge))
}

/// The embedded preview the Auto fits share — ONE extraction per cold fit
/// (#1085) — or why there is none: `NoPreview` when the source was read and
/// yielded nothing, `Unfitted` when it could not be read. The definitive
/// verdict is recorded under `key` so later renders of the same source skip
/// the extraction (#5485); a read failure is not, so a retry can still fit.
pub(super) fn preview_for_fit(
    raw_source: &RawInput<'_>,
    key: Option<&CacheKey>,
) -> std::result::Result<ExtractedPreview, AutoFitOutcome> {
    if key.is_some_and(auto_profile::cache::has_no_preview) {
        return Err(AutoFitOutcome::NoPreview);
    }
    let probe = match raw_source {
        RawInput::Path(p) => auto_profile::preview::probe_for_fit(p),
        RawInput::Bytes { bytes, ext } => Ok(auto_profile::preview::extract_for_fit_from_bytes(
            bytes, ext,
        )),
    };
    match probe {
        Ok(Some(preview)) => Ok(preview),
        Ok(None) => {
            if let Some(key) = key {
                auto_profile::cache::insert_no_preview(key.clone());
            }
            Err(AutoFitOutcome::NoPreview)
        }
        Err(_) => Err(AutoFitOutcome::Unfitted),
    }
}

/// Fit the per-image Auto Profile [`ProfileCurve`] for a RAW WITHOUT rendering
/// an output buffer (#812).
///
/// Develops the PINNED fit prefix ([`develop_display_for_auto_fit`] — the same
/// buffer the CPU render path fits from, #1085) and fits the curve from the
/// resulting f32 sRGB-encoded display buffer against the embedded JPEG.
///
/// It exists so a GPU host (Apple Metal #812, Web WebGL2 #394) can obtain
/// the fitted curve, bake it into a 3D LUT via [`auto_profile::bake_profile_lut`],
/// and apply it on the GPU in the SAME f32 sRGB-encoded display space the
/// CPU path fits in — keeping the GPU and CPU Auto Profile renders from
/// drifting. The host runs AgX + the rec2020→sRGB encode itself (on Apple
/// CoreImage's encode boundary); this entry's only job is the fit.
///
/// `quality` MUST match the quality the host's render uses, or the fitted
/// curve — and thus the per-band bias against the reference — will differ.
///
/// Returns `None` when `model.profile != Profile::Auto`, the embedded JPEG
/// can't be extracted, or the fit is degenerate (see
/// [`auto_profile::fit_curve_from_raw_display`]). The host falls back to
/// plain AgX (= `Profile::Neutral`) on `None`. The fit result is inserted
/// into the shared `auto_profile::cache` LRU so a subsequent CPU render of
/// the same RAW reuses it (and vice-versa) — sound since #1085 because every
/// path fits the same pinned develop.
pub fn fit_profile_curve_from_raw(
    raw: &RawImage,
    model: &AdjustmentModel,
    quality: RenderQuality,
    raw_source: RawInput<'_>,
) -> Option<ProfileCurve> {
    if model.profile != Profile::Auto {
        return None;
    }
    // Same LRU as the render path, but under its OWN origin (#3233): this
    // entry's artifact is a display-CDF curve with no residual, which is
    // not what the pair producers store under the standalone key (acr2
    // keeps an IDENTITY curve there and puts everything in the LUT) — when
    // the two shared a key, whichever fitted first served the other its
    // artifact. A hit here is therefore only ever a previous curve-only fit.
    let auto_cache_key = match &raw_source {
        RawInput::Path(p) => CacheKey::from_path(p, quality),
        RawInput::Bytes { bytes, .. } => Some(CacheKey::from_bytes(bytes, quality)),
    }
    .map(|k| k.with_origin(FitOrigin::CurveOnly));
    if let Some(c) = auto_cache_key.as_ref().and_then(auto_profile::cache::get) {
        return Some(c);
    }
    // Extract BEFORE the multi-second develop — no preview ⇒ no fit possible.
    let preview = preview_for_fit(&raw_source, auto_cache_key.as_ref()).ok()?;
    // Develop the fit at the proxy edge (#3510; #1637/#1647 for the memory
    // side) and shrink the JPEG to match so the pair the curve fits over is
    // ~1.5 MP, not the full embedded preview.
    let mle = Some(auto_fit_max_long_edge(&preview));
    let (pinned, preview) = fit_model_and_preview(model, raw, preview, mle);
    let scene = develop_display_for_auto_fit(raw, &pinned, quality, mle).ok()?;
    let (w, h) = (scene.width as usize, scene.height as usize);
    let pixels: &[f32] = bytemuck::cast_slice(&scene.pixels);
    let fitted = auto_profile::fit_display::fit_curve_from_preview_display(
        preview.image,
        preview.color_space,
        pixels,
        w,
        h,
        raw.orientation,
    );
    if let (Some(key), Some(c)) = (auto_cache_key, fitted.as_ref()) {
        auto_profile::cache::insert(key, c.clone());
    }
    fitted
}

/// Fit BOTH the #550 per-channel curve and the per-image residual 3D LUT for a
/// GPU host that bakes them into ONE composed CIColorCube / texture (#924), or
/// consumes them as two GPU passes (#925 P4b).
///
/// Develops the PINNED fit prefix ([`develop_display_for_auto_fit`], #1085),
/// then delegates to [`auto_profile::apply_pipeline::fit_auto_profile_artifacts`]
/// — fit curve, apply it to the fit buffer, fit the residual on the curved
/// buffer, so the residual's pairs are `(curve(maple), jpeg)` EXACTLY as the
/// CPU render path fits them. Both stages share the `auto_profile::cache` LRUs
/// with the CPU path (the fast path below skips the multi-second develop when
/// everything needed is already cached).
///
/// Env knobs (#1085 semantics): `MAPLE_DISABLE_AUTO_LUT` skips the residual
/// FIT (not just its use) — the host gets `(curve, None)` and bakes the curve
/// only. `MAPLE_AUTO_LUT_STRENGTH` scales the RETURNED residual toward
/// identity ([`ColorLut::with_strength`]); the cache always holds the
/// full-strength fit, so the env value can never be baked into a cached LUT.
///
/// Returns:
/// - `Err(outcome)` when NEITHER stage applies: [`AutoFitOutcome::NoPreview`]
///   when no embedded preview could be extracted (#5458), otherwise
///   [`AutoFitOutcome::Unfitted`] (including not `Profile::Auto`). The host
///   renders plain AgX (= `Profile::Neutral`).
/// - `Ok((curve, residual))` otherwise, where EITHER element may be `None`:
///   * `(Some, Some)` — the full tail; the host bakes `curve ∘ residual`.
///   * `(Some, None)` — curve only (too few residual pairs, or the residual
///     disabled); curve-only bake, byte-identical to the #812 cube.
///   * `(None, Some)` — residual only (degenerate curve but a usable JPEG). The
///     residual was fit on the UN-curved AE-off buffer, so it still
///     brightness-anchors maple→jpeg. This case MUST NOT collapse to plain AgX:
///     an AE-off buffer with no tail renders DARKER than Neutral (#871), so
///     dropping the residual here would make selecting "Auto" *darken* the
///     image.
pub fn fit_auto_profile_from_raw(
    raw: &RawImage,
    model: &AdjustmentModel,
    quality: RenderQuality,
    raw_source: RawInput<'_>,
) -> std::result::Result<FitArtifacts, AutoFitOutcome> {
    fit_auto_profile_from_raw_at_cap(raw, model, quality, raw_source, FitCap::Proxy)
}

/// The `(curve, residual)` pair an Auto Profile fit hands its host.
pub type FitArtifacts = (Option<ProfileCurve>, Option<ColorLut>);

#[path = "auto_fit_cap.rs"]
mod fit_cap;
pub use fit_cap::FitCap;
#[path = "auto_fit_cancellable.rs"]
mod cancellable;
pub use cancellable::fit_auto_profile_from_raw_at_cap_cancellable;

/// [`fit_auto_profile_from_raw`] with an explicit develop cap. `Native`
/// bypasses the artifact cache entirely — its artifacts are not what a cold
/// fit at the RAW-identity key recomputes, so they must never be served to
/// (or read from) the production entries. `Render(edge)` matches the native
/// sized renderer; zero is invalid, and its cache never aliases `Proxy`.
pub fn fit_auto_profile_from_raw_at_cap(
    raw: &RawImage,
    model: &AdjustmentModel,
    quality: RenderQuality,
    raw_source: RawInput<'_>,
    cap: FitCap,
) -> std::result::Result<FitArtifacts, AutoFitOutcome> {
    fit_auto_profile_from_raw_at_cap_cancellable(
        raw,
        model,
        quality,
        raw_source,
        cap,
        CancelToken::never(),
    )
}

/// Cache-only probe (#2035): the fully-resolved Auto Profile fit result for
/// `key`, **iff** a call to [`fit_auto_profile_from_raw`] with the same
/// `model` + key would take its fast path — i.e. both artifacts are already
/// resolvable from the shared LRUs without the multi-second develop. `None`
/// means a fresh fit would still need the RAW (or `model` isn't
/// `Profile::Auto`, where the fit returns no tail anyway).
///
/// This is THE fast-path condition of `fit_auto_profile_from_raw`, extracted
/// so the FFI fit entries (`maple_gpu_fit_auto_profile`,
/// `maple_compute_auto_profile_lut`) can probe it BEFORE paying the
/// full-file `fs::read` + decode their miss path needs — on a session
/// re-open of an already-fit image the probe hit makes the whole FFI call
/// artifact-copy cheap. On a hit the returned pair is byte-identical to what
/// the fit itself would return: same LRU entries, same
/// `MAPLE_DISABLE_AUTO_LUT` / `MAPLE_AUTO_LUT_STRENGTH` env semantics
/// (the cache always holds the full-strength residual; the strength scale is
/// applied on the way out, exactly like the fit's own return).
///
/// A hit requires a cached CURVE (plus a cached LUT unless the residual is
/// env-disabled) — a cached LUT alone is NOT a hit, mirroring the fit: a
/// legitimately-`None` residual can't be distinguished from "never fit" via
/// the cache, so a curve-less state always re-develops.
pub fn cached_auto_profile_fit(
    model: &AdjustmentModel,
    key: Option<&CacheKey>,
) -> Option<(Option<ProfileCurve>, Option<ColorLut>)> {
    if model.profile != Profile::Auto {
        return None;
    }
    let key = key?;
    let cached_curve = auto_profile::cache::get(key)?;
    let lut_disabled = auto_profile::lut::lut_disabled_by_env();
    let cached_lut = if lut_disabled {
        None
    } else {
        // A curve without its paired LUT is a MISS: the develop must fit the residual.
        Some(auto_profile::cache::get_lut(key)?)
    };
    let k = auto_profile::lut::lut_strength_from_env();
    let residual = if k == 1.0 {
        cached_lut
    } else {
        cached_lut.map(|l| l.with_strength(k))
    };
    Some((render_curve(Some(cached_curve)), residual))
        .filter(|(curve, residual)| curve.is_some() || residual.is_some())
}

/// The CPU render path's Auto Profile stage (#1085): obtain the artifacts
/// fitted on `pinned` (the [`fit_develop_model_for`] model, measured once by
/// the caller) and apply them to the render buffer `scene`.
///
/// Two routes to the artifacts:
/// * **Render buffer IS the pinned fit buffer** — when the AE-pinned render
///   model equals [`fit_develop_model_for`] (the caller's model is the
///   default but for `auto_exposure`, and the preview carries the lens
///   vignetting it renders with, #5791) and no external film LUT is engaged,
///   ignoring inactive film metadata, the buffer this render just developed
///   is bit-identical to the pinned fit develop, so the fit samples it
///   directly — the cold-open default-model case, as before #1085.
/// * **Edited model, engaged external film LUT, non-sRGB target, or a
///   render larger than the export fit size**
///   ([`render_fits_at_export_size`]) — fit
///   from a SEPARATE pinned develop
///   ([`fit_artifacts_from_pinned_develop`]); only the APPLY touches the
///   caller's render. Pre-#1085 this case fit from the edited buffer,
///   mapping the user's edits back onto the unchanged JPEG targets —
///   partially cancelling them and poisoning the RAW-keyed cache.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_auto_profile_stage(
    scene: &mut Image,
    raw: &RawImage,
    pinned: &AdjustmentModel,
    active_model: &AdjustmentModel,
    quality: RenderQuality,
    max_long_edge: Option<u32>,
    film_lut: Option<&crate::film::FilmLut>,
    target: encode::TargetPrimaries,
    preview: Option<ExtractedPreview>,
    cache_key: Option<&CacheKey>,
    cached_curve: Option<ProfileCurve>,
    cached_lut: Option<ColorLut>,
) -> (Option<ProfileCurve>, Option<ColorLut>) {
    scene.assert_space(ColorSpace::DisplayEncodedSrgb);
    let (w, h) = (scene.width as usize, scene.height as usize);
    let pinned_pixels = uses_pinned_fit_pixels(active_model, pinned.clone(), film_lut);
    let fits_at_export_size = render_fits_at_export_size(raw, quality, max_long_edge);
    // A P3-encoded buffer carries the same space tag, so only the target says
    // whether these pixels are the sRGB fit domain (#4741).
    if pinned_pixels && !fits_at_export_size && target == encode::TargetPrimaries::Srgb {
        let preview = preview.map(|preview| downsample_preview_for_fit(preview, max_long_edge));
        let pixels: &mut [f32] = bytemuck::cast_slice_mut(&mut scene.pixels);
        let artifacts = auto_profile::apply_pipeline::fit_auto_profile_artifacts(
            pixels,
            w,
            h,
            raw.orientation,
            preview.as_ref(),
            cache_key,
            cached_curve,
            cached_lut,
        );
        if let Some(lut) = &artifacts.1 {
            lut.apply_with_strength(pixels, auto_profile::lut::lut_strength_from_env());
        }
        return artifacts;
    }
    let (curve, residual) = fit_artifacts_from_pinned_develop(
        raw,
        pinned,
        quality,
        max_long_edge,
        preview,
        cache_key,
        cached_curve,
        cached_lut,
    );
    let pixels: &mut [f32] = bytemuck::cast_slice_mut(&mut scene.pixels);
    let curve_applied = !pinned_pixels || auto_profile::apply_pipeline::auto1_enabled_by_env();
    if let Some(c) = curve.as_ref().filter(|_| curve_applied) {
        auto_profile::apply_curve(pixels, c);
    }
    if let Some(l) = &residual {
        l.apply_with_strength(pixels, auto_profile::lut::lut_strength_from_env());
    }
    (curve, residual)
}

/// Obtain the Auto Profile artifacts when the render buffer is not the fit
/// buffer: reuse the cache where possible, otherwise develop `pinned` (the
/// [`fit_develop_model_for`] model, sized like the render that asked, or at
/// [`AUTO_FIT_EXPORT_LE`] for a render larger than it,
/// [`render_fits_at_export_size`]) and fit there. Returns `(curve, residual)`
/// with the residual already honouring `MAPLE_DISABLE_AUTO_LUT`.
#[allow(clippy::too_many_arguments)]
pub(super) fn fit_artifacts_from_pinned_develop(
    raw: &RawImage,
    pinned: &AdjustmentModel,
    quality: RenderQuality,
    max_long_edge: Option<u32>,
    preview: Option<ExtractedPreview>,
    cache_key: Option<&CacheKey>,
    cached_curve: Option<ProfileCurve>,
    cached_lut: Option<ColorLut>,
) -> (Option<ProfileCurve>, Option<ColorLut>) {
    let lut_disabled = auto_profile::lut::lut_disabled_by_env();
    let cached_lut = if lut_disabled { None } else { cached_lut };
    // Everything needed is cached → no develop.
    if cached_curve.is_some() && (lut_disabled || cached_lut.is_some()) {
        return (render_curve(cached_curve), cached_lut);
    }
    // No embedded preview → nothing beyond the cache can be fit.
    let Some(preview) = preview else {
        return (render_curve(cached_curve), cached_lut);
    };
    let (fit_edge, preview) = if render_fits_at_export_size(raw, quality, max_long_edge) {
        let export_edge = auto_fit_export_long_edge(&preview);
        (
            Some(export_edge),
            downsample_preview_for_fit(preview, Some(export_edge)),
        )
    } else {
        (
            max_long_edge,
            downsample_preview_for_fit(preview, max_long_edge),
        )
    };
    let Ok(mut side) = develop_display_for_auto_fit(raw, pinned, quality, fit_edge) else {
        return (render_curve(cached_curve), cached_lut);
    };
    let (w, h) = (side.width as usize, side.height as usize);
    let pixels: &mut [f32] = bytemuck::cast_slice_mut(&mut side.pixels);
    auto_profile::apply_pipeline::fit_auto_profile_artifacts(
        pixels,
        w,
        h,
        raw.orientation,
        Some(&preview),
        cache_key,
        cached_curve,
        cached_lut,
    )
}

#[cfg(test)]
#[path = "auto_fit_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "render_fit_tests.rs"]
mod render_fit_tests;
