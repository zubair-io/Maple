//! A cropped photo's cut renders as the same pixels of the whole frame do
//! (#6936): the effects that read a pixel's place or its surroundings.
use super::gpu_live_test_support::{make_params, owned_arrays, scene_linear_rgba};
use super::*;
use raw_core::types::{Crop, LocalAdjustment, PartialAdjustments, Point2, WbMethod};
use raw_core::view::auto_profile::{curve::ProfileCurve, lut::ColorLut};
use raw_core::xmp::AdjustmentModel;

const FRAME: (u32, u32) = (1200, 800);

fn request(crop: Crop, whole_frame: bool) -> MapleGpuLiveWindowRequest {
    MapleGpuLiveWindowRequest {
        native_width: FRAME.0,
        native_height: FRAME.1,
        shown_long_edge: FRAME.0,
        spatial_layers: 0,
        budget_pixels: u64::MAX,
        crop_left: crop.left,
        crop_top: crop.top,
        crop_right: crop.right,
        crop_bottom: crop.bottom,
        crop_angle: crop.angle,
        whole_frame: whole_frame.into(),
    }
}

fn window(request: &MapleGpuLiveWindowRequest) -> MapleGpuLiveWindow {
    let mut out = MapleGpuLiveWindow::default();
    assert_eq!(unsafe { maple_gpu_live_window(request, &mut out) }, 0);
    out
}

/// The RGB bytes of `model` over `frame`, whole or as `cut` shows it.
fn render(
    frame: &[f32],
    model: &AdjustmentModel,
    cut: Option<(&MapleGpuLiveWindowRequest, &MapleGpuLiveWindow)>,
) -> Vec<u8> {
    let arrays = owned_arrays(model, &ProfileCurve::identity(), &ColorLut::identity(2));
    let mut params = make_params(frame, model, WbMethod::Cat16, 2, &arrays);
    params.input_shape = 1;
    params.profile_curve_len = 0;
    params.residual_lut_size = 0;
    let mut handle = MapleGpuLiveSession {
        inner: std::ptr::null_mut(),
    };
    let (rc, (w, h)) = match cut {
        None => (
            unsafe { maple_gpu_live_open(frame.as_ptr(), FRAME.0, FRAME.1, &mut handle) },
            FRAME,
        ),
        Some((request, window)) => {
            let part: Vec<f32> = (window.y..window.y + window.height)
                .flat_map(|y| {
                    let start = ((y * FRAME.0 + window.x) * 4) as usize;
                    frame[start..start + window.width as usize * 4].iter()
                })
                .copied()
                .collect();
            params.nr_grid_origin_x = window.x as i32;
            params.nr_grid_origin_y = window.y as i32;
            (
                unsafe { maple_gpu_live_open_window(part.as_ptr(), request, window, &mut handle) },
                (window.shown_width, window.shown_height),
            )
        }
    };
    assert_eq!(rc, 0);
    let mut out = vec![0u8; (w * h * 3) as usize];
    unsafe {
        assert_eq!(maple_gpu_live_render(&handle, &params, out.as_mut_ptr()), 0);
        maple_gpu_live_close(&mut handle);
    }
    out
}

fn model(crop: Crop) -> AdjustmentModel {
    AdjustmentModel {
        temperature: 6500.0,
        vignette_amount: -80.0,
        grain_amount: 60.0,
        highlights: -100.0,
        shadows: 100.0,
        clarity: 30.0,
        crop,
        local_adjustments: vec![LocalAdjustment::radial(
            Point2::new(0.4, 0.4),
            Point2::new(0.2, 0.3),
            PartialAdjustments {
                exposure: Some(-1.0),
                ..Default::default()
            },
        )],
        ..Default::default()
    }
}

/// Worst byte difference; the dither's noise follows the shown pixel, so a
/// cut's bytes may round the other way.
fn worst(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

#[test]
fn a_cut_renders_the_whole_frames_own_pixels() {
    let frame = scene_linear_rgba(FRAME.0 as usize, FRAME.1 as usize);
    let crop = Crop {
        left: 0.5,
        top: 0.25,
        right: 0.75,
        bottom: 0.5,
        angle: 0.0,
    };
    let model = model(crop);
    let request = request(crop, false);
    let cut = window(&request);
    assert!(
        cut.width < FRAME.0 && cut.x > 0,
        "the margin leaves a cut: {cut:?}"
    );
    assert_eq!((cut.shown_width, cut.shown_height), (300, 200));
    let whole = render(&frame, &model, None);
    let expected: Vec<u8> = (200..400usize)
        .flat_map(|y| &whole[(y * 1200 + 600) * 3..][..900])
        .copied()
        .collect();
    let actual = render(&frame, &model, Some((&request, &cut)));
    assert!(worst(&actual, &expected) <= 1);
    let flat = render(&frame, &AdjustmentModel::default(), None);
    assert!(worst(&whole, &flat) > 40, "the effects must be visible");
}

#[test]
fn a_straightened_cut_matches_the_whole_frame_shown_through_the_same_crop() {
    let frame = scene_linear_rgba(FRAME.0 as usize, FRAME.1 as usize);
    let crop = Crop {
        left: 0.5,
        top: 0.3,
        right: 0.7,
        bottom: 0.5,
        angle: 5.0,
    };
    let model = model(crop);
    let (cut, whole) = (request(crop, false), request(crop, true));
    let (cut_window, whole_window) = (window(&cut), window(&whole));
    assert_eq!((whole_window.width, whole_window.height), FRAME);
    assert!(cut_window.width < FRAME.0, "{cut_window:?}");
    let a = render(&frame, &model, Some((&cut, &cut_window)));
    let b = render(&frame, &model, Some((&whole, &whole_window)));
    assert!(worst(&a, &b) <= 1);
}

#[test]
fn a_window_that_is_not_its_crops_is_refused() {
    let request = request(
        Crop {
            left: 0.2,
            ..Crop::default()
        },
        false,
    );
    let good = window(&request);
    let pixels = vec![0.2f32; (good.width * good.height * 4) as usize];
    for bad in [
        MapleGpuLiveWindow { x: FRAME.0, ..good },
        MapleGpuLiveWindow {
            shown_width: good.shown_width - 1,
            ..good
        },
        MapleGpuLiveWindow { width: 0, ..good },
    ] {
        let mut handle = MapleGpuLiveSession {
            inner: std::ptr::null_mut(),
        };
        let rc =
            unsafe { maple_gpu_live_open_window(pixels.as_ptr(), &request, &bad, &mut handle) };
        assert_eq!(rc, -3, "{bad:?}");
        assert!(handle.inner.is_null());
    }
}

#[test]
fn the_budget_bounds_the_upload_and_the_shown_edge_bounds_the_picture() {
    for share in [0.9f32, 0.7, 0.4, 0.2, 0.1] {
        for angle in [0.0, 5.0] {
            for whole in [false, true] {
                let crop = Crop {
                    left: 0.05,
                    top: 0.05,
                    right: 0.05 + share,
                    bottom: 0.05 + share,
                    angle,
                };
                let request = MapleGpuLiveWindowRequest {
                    native_width: 8256,
                    native_height: 5504,
                    shown_long_edge: 2400,
                    budget_pixels: 6_000_000,
                    spatial_layers: 2,
                    ..request(crop, whole)
                };
                let cut = window(&request);
                assert!(cut.shown_width <= 2400, "{share} {angle}: {cut:?}");
                let uploaded = u64::from(cut.width) * u64::from(cut.height);
                assert!(uploaded <= 6_000_000, "{share} {angle}: {cut:?}");
            }
        }
    }
}
