//! The size a cropped photo is developed at in the browser (#6933). Which part
//! of it is uploaded is shared with the apps (`raw_core::gpu_host::live_window`).
//!
//! Two limits bound what a crop may cost:
//! - the uploaded part, margin included, never holds more pixels than the
//!   uncropped photo's frame does, so GPU memory and slider ticks stay at the
//!   uncropped photo's;
//! - the develop stays inside `cpu_budget`'s wasm-heap ceiling.
use crate::cpu_budget::clamp_develop_long_edge;
pub(crate) use raw_core::gpu_host::live_window::{cut, part, Part};
use raw_core::gpu_host::live_window::{
    fitted, is_cropped, largest_frame_edge, needs_whole_frame, pixels,
};
use raw_core::image::ExifOrientation;
use raw_core::xmp::AdjustmentModel;

/// The long edge to develop a `sensor`-framed photo at: `target`, or for a
/// cropped one the largest whose kept part still fits `target` and whose
/// uploaded part holds no more pixels than the uncropped frame.
///
/// `sensor` has the file's DefaultCrop taken off; `decoded` is the sensor as
/// decoded. The heap ceiling counts the latter, because the demosaic runs
/// before DefaultCrop. X-Trans and LinearRaw demosaic at full size whatever the
/// edge, so for them the ceiling saves nothing, and a larger edge within it
/// costs nothing: 40 MP X-Trans peaks at 1969 MB at 2560 and 1974 MB at 3864.
pub(crate) fn frame_edge(
    orientation: ExifOrientation,
    sensor: (u32, u32),
    decoded: (u32, u32),
    model: &AdjustmentModel,
    target: u32,
) -> u32 {
    let native = sensor.0.max(sensor.1);
    let ceiling = clamp_develop_long_edge(decoded.0, decoded.1, Some(native)).unwrap_or(native);
    if ceiling <= target || needs_whole_frame(model) || !is_cropped(orientation, sensor, model) {
        return target;
    }
    let budget = pixels(fitted(sensor, target));
    largest_frame_edge(orientation, sensor, model, target, ceiling, budget)
}

#[cfg(test)]
#[path = "web_live_window_margin_tests.rs"]
mod margin_tests;
#[cfg(test)]
#[path = "web_live_window_tests.rs"]
mod tests;
