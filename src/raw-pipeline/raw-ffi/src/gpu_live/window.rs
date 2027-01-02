//! The cut a live session holds of a cropped photo's frame (#6936): the kept
//! part plus the margin the filters read, so that every effect whose result
//! depends on a pixel's place or surroundings matches the export.

use super::*;
use raw_core::gpu_host::live_geometry::windowed_inverse;
use raw_core::gpu_host::live_window::{fitted, largest_frame_edge, part};
use raw_core::image::ExifOrientation;
use raw_core::types::{Crop, LocalAdjustment, PartialAdjustments, Point2};
use raw_core::xmp::AdjustmentModel;
use raw_gpu::{FrameWindow, ShownPart};

/// What the host asks a window for. All sizes are upright pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MapleGpuLiveWindowRequest {
    pub native_width: u32,
    pub native_height: u32,
    /// The most pixels the shown part may have on its long edge.
    pub shown_long_edge: u32,
    /// Local adjustments with a clarity, texture, sharpness, noise or defringe
    /// control engaged.
    pub spatial_layers: u32,
    /// The most pixels the upload may hold, margin included.
    pub budget_pixels: u64,
    pub crop_left: f32,
    pub crop_top: f32,
    pub crop_right: f32,
    pub crop_bottom: f32,
    pub crop_angle: f32,
    /// Nonzero with a dehaze engaged, global or local: its map is measured
    /// over the whole frame.
    pub whole_frame: u8,
}

/// The frame to develop, the part of it to upload and the size shown.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapleGpuLiveWindow {
    pub frame_width: u32,
    pub frame_height: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub shown_width: u32,
    pub shown_height: u32,
}

impl MapleGpuLiveWindowRequest {
    /// The edits that decide the cut, and no others.
    fn model(&self) -> AdjustmentModel {
        let centre = Point2::new(0.5, 0.5);
        let spatial = LocalAdjustment::radial(
            centre,
            centre,
            PartialAdjustments {
                clarity: Some(1.0),
                ..Default::default()
            },
        );
        AdjustmentModel {
            crop: Crop {
                left: self.crop_left,
                top: self.crop_top,
                right: self.crop_right,
                bottom: self.crop_bottom,
                angle: self.crop_angle,
            },
            dehaze: if self.whole_frame != 0 { 1.0 } else { 0.0 },
            local_adjustments: vec![spatial; self.spatial_layers as usize],
            ..Default::default()
        }
    }

    fn resolve(&self) -> Option<MapleGpuLiveWindow> {
        let native = (self.native_width, self.native_height);
        if native.0 == 0 || native.1 == 0 || self.shown_long_edge == 0 {
            return None;
        }
        let model = self.model();
        let upright = ExifOrientation::Normal;
        let edge = largest_frame_edge(
            upright,
            native,
            &model,
            self.shown_long_edge,
            native.0.max(native.1),
            self.budget_pixels,
        );
        let frame = fitted(native, edge);
        let cut = part(upright, frame, &model);
        let (origin, size) = cut.map_or(((0, 0), frame), |p| (p.window.origin, p.size));
        let window = FrameWindow { origin, frame };
        let ((shown_width, shown_height), _) = windowed_inverse(upright, window, size, &model);
        Some(MapleGpuLiveWindow {
            frame_width: frame.0,
            frame_height: frame.1,
            x: origin.0,
            y: origin.1,
            width: size.0,
            height: size.1,
            shown_width,
            shown_height,
        })
    }
}

/// Choose the cut of a cropped photo's frame to upload, and the size to develop
/// that frame at. Pure: no GPU, and cheap enough to ask before every render.
/// Returns 0, or -1 for a null pointer or an empty size.
///
/// # Safety
/// `request` valid for reads, `out` for writes.
#[no_mangle]
pub unsafe extern "C" fn maple_gpu_live_window(
    request: *const MapleGpuLiveWindowRequest,
    out: *mut MapleGpuLiveWindow,
) -> i32 {
    if request.is_null() || out.is_null() {
        return -1;
    }
    catch_panic_rc("gpu_live_window", || match (*request).resolve() {
        Some(window) => {
            *out = window;
            0
        }
        None => -1,
    })
}

/// [`maple_gpu_live_open`] for the cut [`maple_gpu_live_window`] chose:
/// `pixels` holds `window.width x window.height x 4` lanes of the developed
/// frame, uncropped and unrotated. The session renders them in their place in
/// the frame, and presents, reads back and measures only the shown part, at
/// `window.shown_width x window.shown_height`.
///
/// Masks stay in full-frame coordinates: the host must not move them into the
/// crop. Return codes are `maple_gpu_live_open`'s; -1 also covers a null
/// `window` or `request`, -3 a window outside its frame.
///
/// # Safety
/// As `maple_gpu_live_open`, with `request` and `window` valid for reads.
#[no_mangle]
pub unsafe extern "C" fn maple_gpu_live_open_window(
    pixels: *const f32,
    request: *const MapleGpuLiveWindowRequest,
    window: *const MapleGpuLiveWindow,
    handle_out: *mut MapleGpuLiveSession,
) -> i32 {
    if handle_out.is_null() {
        return -1;
    }
    (*handle_out).inner = std::ptr::null_mut();
    if request.is_null() || window.is_null() {
        set_last_error("gpu_live_open_window: null window".into());
        return -1;
    }
    let w = *window;
    let inside = |start: u32, len: u32, full: u32| {
        len > 0 && u64::from(start) + u64::from(len) <= u64::from(full)
    };
    if !inside(w.x, w.width, w.frame_width) || !inside(w.y, w.height, w.frame_height) {
        set_last_error(format!("gpu_live_open_window: {w:?} is outside its frame"));
        return -3;
    }
    let frame = FrameWindow {
        origin: (w.x, w.y),
        frame: (w.frame_width, w.frame_height),
    };
    let size = (w.width, w.height);
    let (dims, inverse) =
        windowed_inverse(ExifOrientation::Normal, frame, size, &(*request).model());
    if dims != (w.shown_width, w.shown_height) {
        set_last_error(format!(
            "gpu_live_open_window: {w:?} shows {dims:?} of this crop"
        ));
        return -3;
    }
    open_session(
        pixels,
        size,
        Some((frame, ShownPart { dims, inverse })),
        handle_out,
    )
}
