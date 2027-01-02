use super::*;
use raw_core::gpu_host::live_geometry::display_dims;
use raw_core::gpu_host::live_window::{margin, SAMPLING_MARGIN_PX};
use raw_core::pipeline::{scene_linear_chain_window_reach_px, ChainWindow};
use raw_core::stages::crop::CropPresentation;
use raw_core::types::{Crop, PartialAdjustments};
use raw_gpu::FrameWindow;

const TARGET: u32 = 2560;
/// 24, 50 and 100 MP, landscape and portrait.
const SENSORS: [(u32, u32); 6] = [
    (5760, 3840),
    (8688, 5792),
    (12288, 8192),
    (3840, 5760),
    (5792, 8688),
    (8192, 12288),
];
const UPRIGHT: ExifOrientation = ExifOrientation::Normal;

fn cropped(share: f32, angle: f32) -> AdjustmentModel {
    let left = (1.0 - share) * 0.4;
    let top = (1.0 - share) * 0.6;
    AdjustmentModel {
        crop: Crop {
            left,
            top,
            right: left + share,
            bottom: top + share,
            angle,
        },
        ..Default::default()
    }
}

fn shown(frame: (u32, u32), model: &AdjustmentModel) -> u32 {
    let dims = CropPresentation::new(&model.crop, frame.0, frame.1).dims;
    dims.0.max(dims.1)
}

#[test]
fn a_crop_never_holds_more_pixels_or_shows_more_than_the_uncropped_photo() {
    for sensor in SENSORS {
        for orientation in [UPRIGHT, ExifOrientation::Rotate90] {
            for share in [0.95, 0.7, 0.4, 0.2, 0.05] {
                for angle in [0.0, 4.0, 90.0] {
                    let model = cropped(share, angle);
                    let edge = frame_edge(orientation, sensor, sensor, &model, TARGET);
                    let frame = fitted(sensor, edge);
                    let part = part(orientation, frame, &model).expect("a cropped photo is cut");
                    let whole = pixels(fitted(sensor, TARGET));
                    let label = format!("{sensor:?} {orientation:?} {share} {angle}: {edge}");
                    assert!(pixels(part.size) <= whole, "{label}");
                    assert!(edge >= TARGET, "{label}");
                    let (w, h) = display_dims(orientation, frame);
                    assert!(shown((w, h), &model) <= TARGET, "{label}");
                    let long = sensor.0.max(sensor.1);
                    let heap = clamp_develop_long_edge(sensor.0, sensor.1, Some(long)).unwrap();
                    assert!(edge <= heap.max(TARGET), "{label}");
                }
            }
        }
    }
}

#[test]
fn a_crop_is_developed_larger_so_its_kept_part_is_sharper() {
    for sensor in SENSORS {
        for share in [0.7, 0.4, 0.2] {
            let model = cropped(share, 0.0);
            let edge = frame_edge(UPRIGHT, sensor, sensor, &model, TARGET);
            let before = shown(fitted(sensor, TARGET), &model);
            let after = shown(fitted(sensor, edge), &model);
            println!("{sensor:?} {share}: {before} -> {after} px, developed at {edge}");
            assert!(after > before);
        }
    }
}

/// The demosaic holds the whole sensor, so a DefaultCrop that brings a photo
/// under the full-develop limit must not lift its heap ceiling.
#[test]
fn the_heap_ceiling_counts_the_sensor_before_default_crop() {
    let decoded = (7360, 4912);
    let sensor = (7360, 4140);
    let native = Some(sensor.0);
    assert_eq!(clamp_develop_long_edge(sensor.0, sensor.1, native), native);
    let model = cropped(0.2, 0.0);
    let edge = frame_edge(UPRIGHT, sensor, decoded, &model, TARGET);
    assert!(edge > TARGET, "a crop is still developed larger: {edge}");
    assert!(edge * 2 <= decoded.0, "half-size demosaic: {edge}");
    // A turned sensor has the same ceiling.
    let turned = frame_edge(UPRIGHT, (4140, 7360), (4912, 7360), &model, TARGET);
    assert!(turned > TARGET && turned * 2 <= 7360, "{turned}");
}

#[test]
fn moving_a_slider_never_asks_for_a_new_cut() {
    use raw_core::types::{LocalAdjustment, Point2};
    let sensor = SENSORS[0];
    let mut quiet = cropped(0.4, 0.0);
    quiet.sharpen_amount = 0.0;
    quiet.nr_color = 0.0;
    let point = PartialAdjustments {
        clarity: Some(1.0),
        ..Default::default()
    };
    quiet.local_adjustments = vec![LocalAdjustment::radial(
        Point2::new(0.5, 0.5),
        Point2::new(0.2, 0.2),
        point,
    )];
    let mut busy = quiet.clone();
    busy.highlights = -90.0;
    busy.shadows = 60.0;
    busy.clarity = 80.0;
    busy.texture = 80.0;
    busy.sharpen_amount = 140.0;
    busy.nr_luminance = 70.0;
    busy.nr_color = 70.0;
    busy.defringe_purple_amount = 12.0;
    busy.vignette_amount = -40.0;
    busy.grain_amount = 50.0;
    busy.local_adjustments[0].adjustments.sharpness = Some(70.0);
    busy.local_adjustments[0].adjustments.defringe = Some(70.0);
    let edge = frame_edge(UPRIGHT, sensor, sensor, &quiet, TARGET);
    assert_eq!(edge, frame_edge(UPRIGHT, sensor, sensor, &busy, TARGET));
    let frame = fitted(sensor, edge);
    let cut = part(UPRIGHT, frame, &quiet).unwrap();
    assert_eq!(Some(cut), part(UPRIGHT, frame, &busy));
    // And the margin is what the busy edit's filters read, or more.
    let reach = scene_linear_chain_window_reach_px(
        &busy,
        ChainWindow {
            x: 0,
            y: 0,
            full_width: frame.0,
            full_height: frame.1,
        },
    );
    assert!(margin(&quiet, frame) >= reach + SAMPLING_MARGIN_PX);
}

#[test]
fn edits_a_cut_cannot_render_keep_the_whole_frame() {
    use raw_core::types::{LocalAdjustment, Point2};
    let dehaze = AdjustmentModel {
        dehaze: 20.0,
        ..cropped(0.4, 0.0)
    };
    let mut mask_dehaze = cropped(0.4, 0.0);
    mask_dehaze.local_adjustments = vec![LocalAdjustment::radial(
        Point2::new(0.5, 0.5),
        Point2::new(0.2, 0.2),
        PartialAdjustments {
            dehaze: Some(20.0),
            ..Default::default()
        },
    )];
    let staged = AdjustmentModel {
        perspective_vertical: 12.0,
        ..cropped(0.4, 4.0)
    };
    for model in [dehaze, mask_dehaze, staged, AdjustmentModel::default()] {
        for sensor in SENSORS {
            assert_eq!(frame_edge(UPRIGHT, sensor, sensor, &model, TARGET), TARGET);
            assert_eq!(part(UPRIGHT, fitted(sensor, TARGET), &model), None);
        }
    }
}

#[test]
fn a_photo_no_larger_than_the_canvas_develops_as_it_is() {
    let small = (2000, 1500);
    let model = cropped(0.4, 0.0);
    assert_eq!(frame_edge(UPRIGHT, small, small, &model, TARGET), TARGET);
    assert!(part(UPRIGHT, small, &model).is_some());
}

#[test]
fn the_cut_takes_the_parts_own_rows() {
    let frame = (5, 4);
    let rgba: Vec<f32> = (0..5 * 4 * 4).map(|lane| lane as f32).collect();
    let part = Part {
        window: FrameWindow {
            origin: (1, 2),
            frame,
        },
        size: (3, 2),
    };
    let (pixels, dims) = cut(rgba.clone(), frame, Some(&part));
    assert_eq!(dims, (3, 2));
    assert_eq!(pixels[..12], rgba[(2 * 5 + 1) * 4..][..12]);
    assert_eq!(pixels[12..], rgba[(3 * 5 + 1) * 4..][..12]);
    assert_eq!(cut(rgba.clone(), frame, None), (rgba, frame));
}
