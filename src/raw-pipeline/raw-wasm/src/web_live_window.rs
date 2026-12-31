//! Which part of the developed frame a live session holds for a cropped photo,
//! and the size that frame is developed at (#6933).
//!
//! Two limits bound what a crop may cost:
//! - the uploaded part, margin included, never holds more pixels than the
//!   uncropped photo's frame does, so GPU memory and slider ticks stay at the
//!   uncropped photo's;
//! - the develop stays inside `cpu_budget`'s wasm-heap ceiling.
use crate::cpu_budget::clamp_develop_long_edge;
use crate::web_live_geometry::{display_dims, source_bounds};
use raw_core::image::ExifOrientation;
use raw_core::pipeline::{scene_linear_chain_window_reach_px, ChainWindow};
use raw_core::stages::crop::CropPresentation;
use raw_core::stages::perspective::Perspective;
use raw_core::types::local_adjustment::PartialAdjustments;
use raw_core::xmp::AdjustmentModel;
use raw_gpu::FrameWindow;

/// Pixels the present's bilinear sampling reads past the shown edge.
const SAMPLING_MARGIN_PX: u32 = 2;

/// A cut of the developed frame, in the frame's own (sensor) framing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    pub window: FrameWindow,
    pub size: (u32, u32),
}

/// Edits the cut cannot render as the whole frame does: dehaze measures its
/// map over the frame, and the two-stage present resamples the whole frame.
fn needs_whole_frame(model: &AdjustmentModel) -> bool {
    let engaged = |v: f32| v.abs() >= 1e-3;
    engaged(model.dehaze)
        || model
            .local_adjustments
            .iter()
            .any(|layer| layer.adjustments.dehaze.is_some_and(engaged))
        || (!Perspective::from_model(model).is_identity()
            && CropPresentation::new(&model.crop, 1000, 1000).resamples)
}

fn is_cropped(orientation: ExifOrientation, frame: (u32, u32), model: &AdjustmentModel) -> bool {
    let (w, h) = display_dims(orientation, frame);
    CropPresentation::new(&model.crop, w, h).dims != (w, h)
}

/// Pixels the filters read past the shown part. Counted with every global
/// neighbourhood slider at full, and every one of a layer that uses any, so
/// dragging them never asks for a new cut.
pub(crate) fn margin(model: &AdjustmentModel, frame: (u32, u32)) -> u32 {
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
            *own = PartialAdjustments {
                clarity: Some(100.0),
                texture: Some(100.0),
                sharpness: Some(100.0),
                luminance_noise: Some(100.0),
                defringe: Some(100.0),
                ..own.clone()
            };
        }
    }
    let window = ChainWindow {
        x: 0,
        y: 0,
        full_width: frame.0,
        full_height: frame.1,
    };
    scene_linear_chain_window_reach_px(&full, window) + SAMPLING_MARGIN_PX
}

/// `sensor` fit to `edge`, as the develop's `downsample_long_edge` rounds it.
fn fitted((w, h): (u32, u32), edge: u32) -> (u32, u32) {
    let long = w.max(h);
    if long <= edge {
        return (w, h);
    }
    let side = |v: u32| (f64::from(v) * f64::from(edge) / f64::from(long)).round() as u32;
    (side(w).max(1), side(h).max(1))
}

fn pixels((w, h): (u32, u32)) -> u64 {
    u64::from(w) * u64::from(h)
}

/// The long edge to develop a `sensor`-framed photo at: `target`, or for a
/// cropped one the largest whose kept part still fits `target` and whose
/// uploaded part holds no more pixels than the uncropped frame.
pub(crate) fn frame_edge(
    orientation: ExifOrientation,
    sensor: (u32, u32),
    model: &AdjustmentModel,
    target: u32,
) -> u32 {
    let native = sensor.0.max(sensor.1);
    let ceiling = clamp_develop_long_edge(sensor.0, sensor.1, Some(native)).unwrap_or(native);
    if ceiling <= target || needs_whole_frame(model) || !is_cropped(orientation, sensor, model) {
        return target;
    }
    let budget = pixels(fitted(sensor, target));
    let fits = |edge: u32| {
        let frame = fitted(sensor, edge);
        let (w, h) = display_dims(orientation, frame);
        let shown = CropPresentation::new(&model.crop, w, h).dims;
        shown.0.max(shown.1) <= target
            && part(orientation, frame, model).is_some_and(|p| pixels(p.size) <= budget)
    };
    let (mut low, mut high) = (target, ceiling);
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        if fits(middle) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low
}

/// The part of a developed `frame` (sensor framing) this model needs, or
/// `None` for the whole of it.
pub(crate) fn part(
    orientation: ExifOrientation,
    frame: (u32, u32),
    model: &AdjustmentModel,
) -> Option<Part> {
    if needs_whole_frame(model) || !is_cropped(orientation, frame, model) {
        return None;
    }
    let margin = margin(model, frame) as f32;
    let (left, top, right, bottom) = source_bounds(orientation, frame, model)?;
    // Float-to-int casts saturate, so a bound outside the frame lands on it.
    let span = |low: f32, high: f32, full: u32| {
        let start = ((low.floor() - margin) as u32).min(full);
        let end = ((high.ceil() + margin) as u32).min(full);
        (end > start).then_some((start, end - start))
    };
    let (x, width) = span(left, right, frame.0)?;
    let (y, height) = span(top, bottom, frame.1)?;
    Some(Part {
        window: FrameWindow {
            origin: (x, y),
            frame,
        },
        size: (width, height),
    })
}

/// The pixels to upload and their dims: `part` of the RGBA `frame`, or all of it.
pub(crate) fn cut(
    rgba: Vec<f32>,
    frame: (u32, u32),
    part: Option<&Part>,
) -> (Vec<f32>, (u32, u32)) {
    let Some(Part { window, size }) = part else {
        return (rgba, frame);
    };
    let lanes = |pixels: u32| pixels as usize * 4;
    let mut out = Vec::with_capacity(lanes(size.0) * size.1 as usize);
    let rows = rgba.chunks_exact(lanes(frame.0));
    for row in rows.skip(window.origin.1 as usize).take(size.1 as usize) {
        out.extend_from_slice(&row[lanes(window.origin.0)..][..lanes(size.0)]);
    }
    (out, *size)
}

#[cfg(test)]
#[path = "web_live_window_tests.rs"]
mod tests;
