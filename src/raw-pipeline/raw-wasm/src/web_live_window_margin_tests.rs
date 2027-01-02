//! The margin runs on every render tick of a cropped photo: it must cover what
//! the filters can read, and copy nothing to find out.
use super::*;
use crate::gpu_render::tests_zero_alloc::allocations;
use raw_core::gpu_host::live_window::{margin, SAMPLING_MARGIN_PX};
use raw_core::pipeline::{scene_linear_chain_window_reach_px, ChainWindow};
use raw_core::types::local_adjustment::{BrushDab, Mask};
use raw_core::types::retouch::{RetouchKind, RetouchSpot};
use raw_core::types::{Crop, LocalAdjustment, PartialAdjustments, Point2};

const SENSOR: (u32, u32) = (5760, 3840);

/// Eight brush masks of 300 dabs, half of them with a detail control, and
/// forty healed spots.
fn painted(crop: Crop) -> AdjustmentModel {
    let layer = |index: usize| {
        let adjustments = PartialAdjustments {
            exposure: Some(0.3),
            clarity: (index % 2 == 0).then_some(20.0),
            ..Default::default()
        };
        let mut layer = LocalAdjustment::brush(adjustments);
        if let Mask::Brush { dabs, digest, .. } = &mut layer.mask {
            *digest = format!("mask-{index}");
            dabs.extend((0..300).map(|dab| {
                let place = Point2::new(dab as f32 / 300.0, 0.1 + index as f32 * 0.1);
                BrushDab::new(place, 0.03, 0.5, 1.0, false)
            }));
        }
        layer
    };
    let spot = |index: usize| {
        let place = Point2::new(index as f32 / 40.0, 0.5);
        RetouchSpot::new(RetouchKind::Heal, place, Point2::new(0.5, 0.2), 0.02)
    };
    AdjustmentModel {
        crop,
        local_adjustments: (0..8).map(layer).collect(),
        retouch_spots: (0..40).map(spot).collect(),
        ..Default::default()
    }
}

fn crop(angle: f32) -> Crop {
    Crop {
        left: 0.3,
        top: 0.2,
        right: 0.7,
        bottom: 0.6,
        angle,
    }
}

#[test]
fn a_render_tick_allocates_nothing_to_place_the_cut() {
    let upright = painted(crop(0.0));
    let straightened = painted(crop(4.0));
    let perspective = AdjustmentModel {
        perspective_vertical: 12.0,
        ..upright.clone()
    };
    let dehazed = AdjustmentModel {
        dehaze: 20.0,
        ..upright.clone()
    };
    let whole = painted(Crop::default());
    assert!(
        allocations::count(|| drop(upright.clone())) > 16,
        "the counter sees a copy"
    );
    for model in [&upright, &straightened, &perspective, &dehazed, &whole] {
        for orientation in [ExifOrientation::Normal, ExifOrientation::Rotate90] {
            let mut edge = 0;
            let count = allocations::count(|| {
                edge = frame_edge(orientation, SENSOR, SENSOR, model, 2560);
                std::hint::black_box(part(orientation, fitted(SENSOR, edge), model));
            });
            assert_eq!(count, 0, "{orientation:?}, developed at {edge}");
        }
    }
}

/// The filters' own reach with the sliders really at full, by copying the model.
fn reach_at_full(model: &AdjustmentModel, frame: (u32, u32)) -> u32 {
    let mut full = AdjustmentModel {
        highlights: 100.0,
        shadows: 100.0,
        clarity: 100.0,
        texture: 100.0,
        sharpen_amount: 150.0,
        sharpen_radius: 3.0,
        nr_luminance: 100.0,
        nr_color: 100.0,
        defringe_purple_amount: 20.0,
        defringe_green_amount: 20.0,
        ..model.clone()
    };
    for layer in &mut full.local_adjustments {
        let own = &mut layer.adjustments;
        let used = [
            own.clarity,
            own.texture,
            own.sharpness,
            own.luminance_noise,
            own.defringe,
        ];
        if used.into_iter().flatten().any(|v| v.abs() >= 1e-3) {
            own.clarity = Some(100.0);
            own.texture = Some(100.0);
            own.sharpness = Some(100.0);
            own.luminance_noise = Some(100.0);
            own.defringe = Some(100.0);
        }
    }
    let window = ChainWindow {
        x: 0,
        y: 0,
        full_width: frame.0,
        full_height: frame.1,
    };
    scene_linear_chain_window_reach_px(&full, window)
}

#[test]
fn the_margin_is_the_filters_reach_with_every_slider_at_full() {
    type Set = fn(&mut PartialAdjustments);
    let controls: [Set; 6] = [
        |a| a.clarity = Some(-5.0),
        |a| a.texture = Some(5.0),
        |a| a.sharpness = Some(5.0),
        |a| a.luminance_noise = Some(5.0),
        |a| a.defringe = Some(5.0),
        |a| a.exposure = Some(1.0),
    ];
    let mut models = vec![AdjustmentModel::default(), painted(crop(0.0))];
    for set in controls {
        let mut model = painted(crop(0.0));
        for layer in &mut model.local_adjustments[..3] {
            layer.adjustments = PartialAdjustments::default();
            set(&mut layer.adjustments);
        }
        models.push(model);
    }
    for model in &models {
        for edge in [480, 2560, 4644, 8688] {
            let frame = fitted((8688, 5792), edge);
            let expected = reach_at_full(model, frame) + SAMPLING_MARGIN_PX;
            assert_eq!(margin(model, frame), expected, "at {edge}");
        }
    }
}
