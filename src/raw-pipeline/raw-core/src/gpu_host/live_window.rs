//! Which part of the developed frame a live session holds for a cropped photo,
//! and the size that frame is developed at (#6933, #6936).
//!
//! The uploaded part, margin included, never holds more pixels than the host's
//! budget, so GPU memory and slider ticks stay bounded whatever the crop.
use super::live_geometry::{display_dims, source_bounds};
use crate::image::ExifOrientation;
use crate::pipeline::scene_linear_chain_window_full_reach_px;
use crate::stages::crop::CropPresentation;
use crate::stages::perspective::Perspective;
use crate::xmp::AdjustmentModel;
use raw_gpu::FrameWindow;

/// Pixels the present's bilinear sampling reads past the shown edge.
pub const SAMPLING_MARGIN_PX: u32 = 2;

/// A cut of the developed frame, in the frame's own (sensor) framing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub window: FrameWindow,
    pub size: (u32, u32),
}

/// Edits the cut cannot render as the whole frame does: dehaze measures its
/// map over the frame, and the two-stage present resamples the whole frame.
pub fn needs_whole_frame(model: &AdjustmentModel) -> bool {
    let engaged = |v: f32| v.abs() >= 1e-3;
    engaged(model.dehaze)
        || model
            .local_adjustments
            .iter()
            .any(|layer| layer.adjustments.dehaze.is_some_and(engaged))
        || (!Perspective::from_model(model).is_identity()
            && CropPresentation::new(&model.crop, 1000, 1000).resamples)
}

pub fn is_cropped(
    orientation: ExifOrientation,
    frame: (u32, u32),
    model: &AdjustmentModel,
) -> bool {
    let (w, h) = display_dims(orientation, frame);
    CropPresentation::new(&model.crop, w, h).dims != (w, h)
}

/// Pixels the filters read past the shown part. Counted with every global
/// neighbourhood slider at full, and every one of a layer that uses any, so
/// dragging them never asks for a new cut. Runs on every render tick, several
/// times for a crop, so nothing on the way here may allocate.
pub fn margin(model: &AdjustmentModel, frame: (u32, u32)) -> u32 {
    scene_linear_chain_window_full_reach_px(model, frame.0.max(frame.1)) + SAMPLING_MARGIN_PX
}

/// `sensor` fit to `edge`, as the develop's `downsample_long_edge` rounds it.
pub fn fitted((w, h): (u32, u32), edge: u32) -> (u32, u32) {
    let long = w.max(h);
    if long <= edge {
        return (w, h);
    }
    let side = |v: u32| (f64::from(v) * f64::from(edge) / f64::from(long)).round() as u32;
    (side(w).max(1), side(h).max(1))
}

pub fn pixels((w, h): (u32, u32)) -> u64 {
    u64::from(w) * u64::from(h)
}

/// The largest long edge, from `shown_edge` up to `ceiling`, to develop a
/// `sensor`-framed photo at so that its kept part fits `shown_edge` and its
/// uploaded part holds at most `budget` pixels.
pub fn largest_frame_edge(
    orientation: ExifOrientation,
    sensor: (u32, u32),
    model: &AdjustmentModel,
    shown_edge: u32,
    ceiling: u32,
    budget: u64,
) -> u32 {
    let fits = |edge: u32| {
        let frame = fitted(sensor, edge);
        let (w, h) = display_dims(orientation, frame);
        let shown = CropPresentation::new(&model.crop, w, h).dims;
        let uploaded = part(orientation, frame, model).map_or(frame, |p| p.size);
        shown.0.max(shown.1) <= shown_edge && pixels(uploaded) <= budget
    };
    let (mut low, mut high) = (shown_edge.min(ceiling), ceiling);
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
pub fn part(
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
pub fn cut(rgba: Vec<f32>, frame: (u32, u32), part: Option<&Part>) -> (Vec<f32>, (u32, u32)) {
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
