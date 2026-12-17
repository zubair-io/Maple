//! Tests for the Auto Profile fit entry points (`auto_fit.rs`) — split into a
//! sibling file so `auto_fit.rs` stays under the 600-LOC hard budget. Test
//! contents were moved verbatim.

use super::super::auto_fit_model::{fit_develop_model, fit_develop_model_for};
use super::*;
use crate::types::adjustment::AutoExposureMode;

#[test]
fn auto2_cached_artifacts_omit_the_curve_used_only_as_a_cache_marker() {
    let _guard = auto_profile::cache::test_lock();
    let key = CacheKey::from_bytes(b"auto2-curve-presence-regression", RenderQuality::Full);
    let model = AdjustmentModel {
        profile: Profile::Auto,
        ..AdjustmentModel::default()
    };
    let lut = ColorLut::identity(5);
    auto_profile::cache::insert(key.clone(), ProfileCurve::identity());
    auto_profile::cache::insert_lut(key.clone(), lut.clone());
    let (curve, residual) = cached_auto_profile_fit(&model, Some(&key)).unwrap();
    assert!(
        curve.is_none(),
        "Auto 2 applies only the residual in the default CPU render"
    );
    assert_eq!(residual.unwrap().sample([1.; 3]), [1.; 3]);
    let mut white = vec![1.; 3];
    let (curve, residual) = auto_profile::apply_pipeline::fit_auto_profile_artifacts(
        &mut white,
        1,
        1,
        crate::image::ExifOrientation::Normal,
        None,
        None,
        Some(ProfileCurve::identity()),
        Some(lut),
    );
    assert!(curve.is_none());
    assert_eq!(white, [1.; 3]);
    assert_eq!(residual.unwrap().sample([1.; 3]), [1.; 3]);
}

#[test]
fn cached_fit_with_nothing_to_apply_is_a_miss() {
    let _guard = auto_profile::cache::test_lock();
    let key = CacheKey::from_bytes(b"5045-env-disabled-lut-probe", RenderQuality::Full);
    let model = AdjustmentModel {
        profile: Profile::Auto,
        ..AdjustmentModel::default()
    };
    auto_profile::cache::insert(key.clone(), ProfileCurve::identity());
    auto_profile::cache::insert_lut(key.clone(), ColorLut::identity(5));
    assert!(cached_auto_profile_fit(&model, Some(&key)).is_some());
    std::env::set_var("MAPLE_DISABLE_AUTO_LUT", "1");
    let probe = cached_auto_profile_fit(&model, Some(&key));
    std::env::remove_var("MAPLE_DISABLE_AUTO_LUT");
    assert!(probe.is_none());
}

/// A caller model with every fit-relevant field deliberately non-default,
/// so anything leaking through `fit_develop_model` is unmissable.
fn heavily_edited_model() -> AdjustmentModel {
    AdjustmentModel {
        auto_exposure: AutoExposureMode::On,
        exposure: 1.5,
        brightness: 30.0,
        contrast: 40.0,
        temperature: 4200.0,
        tint: -8.0,
        highlights: -60.0,
        shadows: 55.0,
        whites: 20.0,
        blacks: -20.0,
        vibrance: 25.0,
        saturation: -10.0,
        richness: 85.0,
        clarity: 35.0,
        texture: 15.0,
        dehaze: 12.0,
        nr_color: 80.0,
        nr_luminance: 17.0,
        sharpen_amount: 120.0,
        sharpen_radius: 2.5,
        capture_sharpening_amount: 65.0,
        profile: Profile::Auto,
        ..AdjustmentModel::default()
    }
}

/// #1085 contract (INVERTS the pre-#1085 pin, which asserted the caller's
/// exposure/WB/contrast SURVIVED into the fit model — that test encoded
/// the bug this ticket fixes): the fit model is the DEFAULT model with
/// only `auto_exposure: Off` pinned and the caller's `profile` carried.
/// No caller edit may leak into the fit develop, and the #972 high-freq
/// zeroing is gone — the fit runs the DEFAULT NR/sharpen, exactly like
/// the harness-gated CPU fit.
#[test]
fn fit_develop_model_pins_defaults_ignoring_caller_edits() {
    let model = heavily_edited_model();
    let fit = fit_develop_model(&model);

    // The whole-struct pin: default model + AE Off + profile carried.
    // Catches any future field addition leaking through too.
    let expected = AdjustmentModel {
        auto_exposure: AutoExposureMode::Off,
        profile: model.profile,
        ..AdjustmentModel::default()
    };
    assert_eq!(fit, expected, "fit model must be the AE-off default model");

    // Spot-assert the inversion explicitly so a regression reads clearly:
    // (a) caller edits do NOT survive (the #1085 bug had them surviving) …
    assert_eq!(fit.exposure, 0.0, "caller exposure must not reach the fit");
    assert_eq!(fit.contrast, 0.0, "caller contrast must not reach the fit");
    assert_eq!(fit.whites, 0.0, "caller whites must not reach the fit");
    assert_eq!(fit.temperature, 6500.0, "caller WB must not reach the fit");
    // (b) … the #972 zeroing is REMOVED — defaults, not zeroes, so the fit
    //     input matches the harness-gated default-model CPU develop …
    assert_eq!(fit.nr_color, 25.0, "fit runs the DEFAULT nr_color");
    assert_eq!(fit.sharpen_amount, 40.0, "fit runs the DEFAULT sharpen");
    // (c) … AE stays pinned Off (#550/#871) and profile is carried.
    assert_eq!(fit.auto_exposure, AutoExposureMode::Off);
    assert_eq!(fit.profile, Profile::Auto);
}

/// #2035: the cache-only probe hits IFF both artifacts are cached under
/// the exact `(source, quality)` key, and returns exactly the cached
/// values. Pure in-memory (`CacheKey::from_bytes` on unique synthetic
/// byte strings — no file, structurally proving a hit needs no RAW
/// read), so no fixture and no cross-test cache interference.
#[test]
fn cached_fit_probe_hits_only_when_fully_cached() {
    use crate::view::auto_profile::cache;
    use crate::view::auto_profile::curve::ProfileCurve;

    // Shares the process-wide cache with `cache_tests` (#3233).
    let _g = cache::test_lock();

    let auto = AdjustmentModel::default();
    assert_eq!(auto.profile, Profile::Auto);
    let neutral = AdjustmentModel {
        profile: Profile::Neutral,
        ..AdjustmentModel::default()
    };

    // Cold key (never inserted) → miss.
    let cold = CacheKey::from_bytes(b"2035-probe-cold-unique-0001", RenderQuality::Preview);
    assert!(cached_auto_profile_fit(&auto, Some(&cold)).is_none());
    // No key at all (un-stattable path) → miss.
    assert!(cached_auto_profile_fit(&auto, None).is_none());

    // Curve alone → still a miss (the residual can't be told apart from
    // "never fit"; the develop must run).
    let half = CacheKey::from_bytes(b"2035-probe-curve-only-unique-0002", RenderQuality::Preview);
    cache::insert(half.clone(), ProfileCurve::identity());
    assert!(
        cached_auto_profile_fit(&auto, Some(&half)).is_none(),
        "a cached curve WITHOUT its paired LUT must not probe as a hit"
    );

    // Curve + LUT → hit, with exactly the cached artifacts.
    let full = CacheKey::from_bytes(b"2035-probe-full-unique-0003", RenderQuality::Preview);
    let mut lut = crate::view::auto_profile::lut::ColorLut::identity(5);
    lut.data[0] = 0.25; // recognisable tag
    cache::insert(full.clone(), ProfileCurve::identity());
    cache::insert_lut(full.clone(), lut.clone());
    let (curve, residual) =
        cached_auto_profile_fit(&auto, Some(&full)).expect("fully-cached key must hit");
    let expected_curve =
        auto_profile::apply_pipeline::auto1_enabled_by_env().then(ProfileCurve::identity);
    assert_eq!(curve, expected_curve);
    assert_eq!(residual, Some(lut));

    // Not Profile::Auto → no tail regardless of cache state.
    assert!(
        cached_auto_profile_fit(&neutral, Some(&full)).is_none(),
        "non-Auto model must never probe as a hit"
    );

    // #2035 quality discriminant: the SAME bytes at a DIFFERENT quality
    // is a different key → miss (Preview-fit artifacts can't serve Full).
    let other_quality = CacheKey::from_bytes(b"2035-probe-full-unique-0003", RenderQuality::Full);
    assert!(
        cached_auto_profile_fit(&auto, Some(&other_quality)).is_none(),
        "a Preview-keyed fit must not serve a Full-quality probe"
    );
}

/// #1085 determinism: the fit develop — and therefore the fitted curve —
/// is IDENTICAL under different caller models. Compares the developed fit
/// buffers bit-for-bit, then the fitted curve coefficients exactly.
/// Bypasses the `auto_profile::cache` entirely (fits straight from the
/// buffers) so a cross-test cache hit can't mask a real divergence — the
/// pre-#1085 pitfall that kept this assertion untestable.
#[test]
#[cfg_attr(not(feature = "fixtures"), ignore)]
fn fit_is_identical_under_different_caller_models() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../test-fixtures/raws/test_0017.dng");
    if !path.exists() {
        return;
    }
    let bytes = std::fs::read(&path).expect("read raw");
    let raw = crate::decode::decode_bytes(&bytes, "dng").expect("decode");

    let default_model = AdjustmentModel::default();
    let edited_model = heavily_edited_model();
    // Preview quality + sized develop keep the fixture test fast; the
    // pinned-model contract is quality/size-agnostic.
    let q = RenderQuality::Preview;
    let mle = Some(1024);
    let scene_a = develop_display_for_auto_fit(&raw, &fit_develop_model(&default_model), q, mle)
        .expect("fit develop (default caller)");
    let scene_b = develop_display_for_auto_fit(&raw, &fit_develop_model(&edited_model), q, mle)
        .expect("fit develop (edited caller)");
    assert_eq!(
        (scene_a.width, scene_a.height),
        (scene_b.width, scene_b.height)
    );
    assert_eq!(
        scene_a.pixels, scene_b.pixels,
        "the pinned fit develop must be BIT-identical regardless of the \
         caller's model — a difference means a caller field leaked into \
         the fit prefix (#1085)"
    );

    // And the fitted curve coefficients agree exactly (one shared
    // extraction so the preview can't be the variable).
    let preview = auto_profile::preview::extract_for_fit(&path).expect("test_0017 embedded JPEG");
    let (w, h) = (scene_a.width as usize, scene_a.height as usize);
    let fit = |scene: &Image| {
        auto_profile::fit_display::fit_curve_from_preview_display(
            preview.image.clone(),
            preview.color_space,
            bytemuck::cast_slice(&scene.pixels),
            w,
            h,
            raw.orientation,
        )
        .expect("curve fit")
    };
    let curve_a = fit(&scene_a);
    let curve_b = fit(&scene_b);
    assert_eq!(
        curve_a, curve_b,
        "fitted curves must be coefficient-identical under different \
         caller models (#1085)"
    );
}

/// #3233 / #3235: which cache entry a render's fit lands in. A render no
/// larger than the export fit size gets its own size-keyed entry; a larger
/// one shares the export-size fit (#6279).
#[test]
fn render_fit_origin_keys_on_develop_size() {
    use crate::view::auto_profile::cache::FitOrigin;
    // A develop no larger than 3072 px fits at its own size and keys on its
    // cap; a cap at or above the sensor IS the native develop.
    for cap in [768, 1280, 1536, 1537, 3072] {
        assert_eq!(
            fit_origin_for(6000, 6000, Some(cap)),
            FitOrigin::Render(Some(cap))
        );
    }
    assert_eq!(fit_origin_for(3000, 3000, None), FitOrigin::Render(None));
    assert_eq!(
        fit_origin_for(3000, 3000, Some(4096)),
        FitOrigin::Render(None)
    );
    // A half-size Preview develop is what is compared, not the sensor.
    assert_eq!(fit_origin_for(6000, 3000, None), FitOrigin::Render(None));
    assert_eq!(
        fit_origin_for(6000, 3000, Some(4096)),
        FitOrigin::Render(Some(4096))
    );
    // A larger develop shares the export-size fit.
    assert_eq!(
        fit_origin_for(6000, 6000, Some(3073)),
        FitOrigin::ExportSize
    );
    assert_eq!(fit_origin_for(6000, 6000, None), FitOrigin::ExportSize);
    assert_eq!(
        fit_origin_for(6000, 6000, Some(9000)),
        FitOrigin::ExportSize
    );
    assert_eq!(fit_origin_for(11648, 5824, None), FitOrigin::ExportSize);
}

/// The size compared is the develop's: the default-cropped frame, halved
/// for a Preview-quality Bayer develop, never the raw sensor buffer.
#[test]
fn export_size_rule_measures_the_cropped_develop() {
    use crate::image::{CfaPattern, CropRect};
    let sensor = |width: u32, crop_w: u32, cfa: CfaPattern| RawImage {
        width,
        height: 2000,
        cfa,
        crop_rect: Some(CropRect {
            x: 0,
            y: 0,
            w: crop_w,
            h: 2000,
        }),
        ..crate::lens_profile::lensfun::tests_auto::sony()
    };
    let full = RenderQuality::Full;
    let preview = RenderQuality::Preview;
    assert!(!render_fits_at_export_size(
        &sensor(3100, 3000, CfaPattern::LinearRgb),
        full,
        None
    ));
    assert!(render_fits_at_export_size(
        &sensor(3100, 3100, CfaPattern::LinearRgb),
        full,
        None
    ));
    assert!(!render_fits_at_export_size(
        &sensor(6192, 6000, CfaPattern::Rggb),
        preview,
        None
    ));
    assert!(render_fits_at_export_size(
        &sensor(6192, 6192, CfaPattern::Rggb),
        preview,
        None
    ));
    assert!(render_fits_at_export_size(
        &sensor(6192, 6000, CfaPattern::Rggb),
        full,
        None
    ));
}

#[test]
fn export_size_fit_develops_at_3072_or_the_smaller_preview() {
    use crate::view::auto_profile::preview::{ExtractedPreview, JpegColorSpace};
    let preview = |w: u32, h: u32| ExtractedPreview {
        image: image::DynamicImage::new_rgb8(w, h),
        color_space: JpegColorSpace::SRgb,
    };
    assert_eq!(
        auto_fit_export_long_edge(&preview(5760, 3840)),
        AUTO_FIT_EXPORT_LE
    );
    assert_eq!(auto_fit_export_long_edge(&preview(2000, 3000)), 3000);
    assert_eq!(auto_fit_export_long_edge(&preview(1024, 683)), 1024);
}

#[test]
fn standalone_fit_proxies_every_sensor_to_the_proxy_edge_3510() {
    use crate::view::auto_profile::preview::{ExtractedPreview, JpegColorSpace};
    let preview = |w: u32, h: u32| ExtractedPreview {
        image: image::DynamicImage::new_rgb8(w, h),
        color_space: JpegColorSpace::SRgb,
    };
    // A 6000-px body's 6000-px embedded JPEG → 1536 proxy (pre-#3510 this
    // sensor developed at native resolution and fit 24 M pairs).
    assert_eq!(
        auto_fit_max_long_edge(&preview(6000, 4000)),
        AUTO_FIT_PROXY_LE
    );
    // A body whose embedded JPEG is smaller than the proxy fits at its size.
    assert_eq!(auto_fit_max_long_edge(&preview(960, 640)), 960);
    assert_eq!(auto_fit_max_long_edge(&preview(1536, 1024)), 1536);
}

/// #6632: a render-size fit pairs the embedded preview shrunk to its own
/// develop, so its cost follows the render and not the size of the JPEG.
#[test]
fn a_render_size_fit_pairs_the_preview_at_its_own_size() {
    use crate::image::CfaPattern;
    use crate::view::auto_profile::preview_vignetting::tests::{frame, preview};

    let _guard = auto_profile::cache::test_lock();
    let raw = frame(CfaPattern::Rggb);
    let embedded = preview(&raw, 1.0);
    let edge = embedded.image.width().max(embedded.image.height()) / 2;
    let shrunk = downsample_preview_for_fit(embedded.clone(), Some(edge));
    assert_eq!(shrunk.image.width().max(shrunk.image.height()), edge);
    let pinned = fit_develop_model_for(&AdjustmentModel::default(), &raw, Some(&embedded));
    let fit = |paired: ExtractedPreview| {
        fit_artifacts_from_pinned_develop(
            &raw,
            &pinned,
            RenderQuality::Amaze,
            Some(edge),
            Some(paired),
            None,
            None,
            None,
        )
    };
    let fitted = fit(embedded);
    assert!(fitted.1.is_some(), "the synthetic frame must fit");
    assert_eq!(fitted, fit(shrunk));
}
