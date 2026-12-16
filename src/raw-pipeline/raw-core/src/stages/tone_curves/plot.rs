//! Geometry an editor's tone curve plot draws the parametric regions with: where the
//! split points sit on the plot's `[0, 1]` authoring axis, and how strongly each region
//! weighs every input. Read straight from the curve builder's own region model, so the
//! shading a plot draws is the window the render applies. No pixels pass through here.

use super::parametric::{
    axis_to_authoring_x, ordered_splits, region_centres, region_windows, AXIS_MIDTONE,
    AXIS_UNITS_PER_STOP, MIDGREY,
};
use super::REF_MAX;
use crate::xmp::AdjustmentModel;

/// Authoring `x` of a region-axis coordinate (`[0, 100]`, midgrey at 50).
pub fn parametric_axis_to_x(axis: f32) -> f32 {
    axis_to_authoring_x(axis)
}

/// Region-axis coordinate of an authoring `x`; the black point sits at axis 0.
pub fn parametric_x_to_axis(x: f32) -> f32 {
    if x > 0.0 {
        AXIS_MIDTONE + AXIS_UNITS_PER_STOP * (x * REF_MAX / MIDGREY).log2()
    } else {
        0.0
    }
}

/// The model's shadow, midtone and highlight split points after the curve builder's
/// order repair, in region-axis units.
pub fn parametric_splits(model: &AdjustmentModel) -> [f32; 3] {
    let (shadow, midtone, highlight) = ordered_splits(
        model.parametric_shadow_split,
        model.parametric_midtone_split,
        model.parametric_highlight_split,
    );
    [shadow, midtone, highlight]
}

/// `samples + 1` evenly spaced `(x, weight)` points of one region's window across the
/// authoring domain. Regions run shadows, darks, lights, highlights (0 to 3).
pub fn parametric_region_preview(
    model: &AdjustmentModel,
    region: usize,
    samples: usize,
) -> Vec<(f32, f32)> {
    let [shadow, midtone, highlight] = parametric_splits(model);
    let centres = region_centres(shadow, midtone, highlight);
    let steps = samples.max(1);
    let region = region.min(3);
    (0..=steps)
        .map(|index| {
            let x = index as f32 / steps as f32;
            let (weights, _) = region_windows(parametric_x_to_axis(x), &centres);
            (x, weights[region].clamp(0.0, 1.0))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axis_round_trips_through_authoring_x() {
        for axis in [10.0, 25.0, 50.0, 75.0, 90.0] {
            let back = parametric_x_to_axis(parametric_axis_to_x(axis));
            assert!((back - axis).abs() < 1e-3, "{axis} → {back}");
        }
        assert!((parametric_axis_to_x(50.0) - MIDGREY / REF_MAX).abs() < 1e-6);
        assert_eq!(parametric_x_to_axis(0.0), 0.0);
    }

    #[test]
    fn region_windows_peak_in_their_own_region() {
        let model = AdjustmentModel::default();
        let peak = |region| {
            parametric_region_preview(&model, region, 256)
                .into_iter()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(x, _)| parametric_x_to_axis(x))
                .unwrap_or_default()
        };
        let peaks = [0, 1, 2, 3].map(peak);
        assert!(peaks.windows(2).all(|pair| pair[0] < pair[1]), "{peaks:?}");
        let shadows = parametric_region_preview(&model, 0, 8);
        assert_eq!(shadows[0], (0.0, 1.0));
        assert!(shadows
            .iter()
            .all(|(_, weight)| (0.0..=1.0).contains(weight)));
    }

    #[test]
    fn splits_follow_the_builders_order_repair() {
        let model = AdjustmentModel {
            parametric_shadow_split: 60.0,
            parametric_midtone_split: 50.0,
            parametric_highlight_split: 40.0,
            ..AdjustmentModel::default()
        };
        let [shadow, midtone, highlight] = parametric_splits(&model);
        assert!(shadow < midtone && midtone < highlight);
        assert_eq!(
            parametric_splits(&AdjustmentModel::default()),
            [25.0, 50.0, 75.0]
        );
    }
}
