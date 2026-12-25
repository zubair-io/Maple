//! The part of the develop that a zoomed-in embedded preview shows.
//!
//! Every Auto fit pairs the develop and the preview by position in the frame.
//! A preview that covers only the middle of the RAW therefore pairs different
//! scene points, and the fitted tail averages towards grey. Cropping the fit
//! buffer to the previewed view restores the pairing for all of them.
use super::{fit_registration, lut::ColorLut, paired_observations, preview::ExtractedPreview};
use crate::image::ExifOrientation;

pub(super) struct SharedView {
    pub pixels: Vec<f32>,
    pub width: usize,
    pub height: usize,
}

/// The centred crop of `pixels` the preview covers, or `None` when the two
/// already share a frame. The crop is centred, so it holds in both the sensor
/// and the display orientation.
pub(super) fn shared_view(
    pixels: &[f32],
    width: usize,
    height: usize,
    orientation: ExifOrientation,
    preview: &ExtractedPreview,
) -> Option<SharedView> {
    let grid = paired_observations::build_geometry(
        pixels,
        width,
        height,
        orientation,
        preview,
        &ColorLut::identity(2),
    )?;
    let scale = fit_registration::estimate_zoom(&grid)?;
    let cropped = |edge: usize| ((edge as f64 * scale).round() as usize).clamp(1, edge);
    let (cw, ch) = (cropped(width), cropped(height));
    let (left, top) = ((width - cw) / 2, (height - ch) / 2);
    Some(SharedView {
        pixels: pixels
            .chunks_exact(width * 3)
            .skip(top)
            .take(ch)
            .flat_map(|row| &row[left * 3..(left + cw) * 3])
            .copied()
            .collect(),
        width: cw,
        height: ch,
    })
}

#[cfg(test)]
#[path = "preview_framing_tests.rs"]
mod tests;
