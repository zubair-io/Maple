//! Where the photo sits in the editor window. The photo keeps Preview's frame, so going
//! from Preview to the editor never moves or resizes it: the header and the controls
//! float over it. The crop tool insets the photo and its overlay together by
//! the Mac's crop margins, so every handle stays clear of the chrome and can be grabbed.
use super::chrome::{controls_width, rail_is_row, row_height};

/// The crop tool's insets, the Mac's `EditorCropGeometry.insets`, in points.
/// The top clears the floating header.
const CROP_TOP: f32 = 76.0;
/// At the left, and at the bottom above the path line: room for a handle's grab zone.
const CROP_HANDLE_MARGIN: f32 = 32.0;
/// The gap kept clear of the side controls.
const CROP_CONTROLS_CLEARANCE: f32 = 16.0;
/// The crop panel over a rail along the foot.
const CROP_PANEL_HEIGHT: f32 = 212.0;

/// A rect in window points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Room {
    /// The room in device pixels, the size frames are developed for.
    pub fn pixels(&self, scale: f32) -> (u32, u32) {
        ((self.width * scale) as u32, (self.height * scale) as u32)
    }
}

/// The photo's room in a `window` of that size (points). Outside the crop tool it is
/// Preview's frame: the window less Preview's `info` pane, `0.0` when that is closed.
pub fn canvas_room(window: (f32, f32), info: f32, cropping: bool) -> Room {
    let (width, height) = window;
    let (left, top, right, bottom) = if cropping && rail_is_row(width - info) {
        (
            CROP_HANDLE_MARGIN,
            CROP_TOP,
            width - info - CROP_HANDLE_MARGIN,
            height - row_height() - CROP_PANEL_HEIGHT - CROP_HANDLE_MARGIN,
        )
    } else if cropping {
        (
            CROP_HANDLE_MARGIN,
            CROP_TOP,
            width - info - controls_width() - CROP_CONTROLS_CLEARANCE,
            height - crate::breadcrumb::HEIGHT - CROP_HANDLE_MARGIN,
        )
    } else {
        (0.0, 0.0, width - info, height)
    };
    Room {
        left,
        top,
        width: (right - left).max(1.0),
        height: (bottom - top).max(1.0),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use raw_core::{
        stages::crop::CropPresentation,
        types::{adjustment::AdjustmentModel, Crop},
    };

    use super::*;
    use crate::editor::{canvas::Source, framing::framing, header::header_bottom};

    const WINDOW: (f32, f32) = (1444.0, 902.0);

    fn source() -> Source {
        Source {
            raw: None,
            bytes: Arc::new(Vec::new()),
            ext: "dng".into(),
            display: (12288, 8192),
        }
    }

    /// The window rect a sharp frame of `model` is drawn at, in points.
    fn drawn(model: &AdjustmentModel, room: Room, scale: f32) -> (f32, f32, f32, f32) {
        let source = source();
        let canvas = room.pixels(scale);
        let edge = source.viewport_edge(model, canvas);
        let fit = edge as f32 / 12288.0;
        let full = (
            (12288.0 * fit).round() as u32,
            (8192.0 * fit).round() as u32,
        );
        let frame = CropPresentation::new(&model.crop, full.0, full.1).dims;
        let image = framing(
            frame,
            Some(&model.crop),
            &model.crop,
            Some(source.display),
            canvas,
        )
        .image;
        assert_eq!(
            (image.width, image.height),
            (f64::from(frame.0), f64::from(frame.1)),
            "a sharp frame is drawn 1:1"
        );
        (
            room.left + image.x as f32 / scale,
            room.top + image.y as f32 / scale,
            image.width as f32 / scale,
            image.height as f32 / scale,
        )
    }

    fn square() -> AdjustmentModel {
        AdjustmentModel {
            crop: Crop {
                left: 0.166667,
                right: 0.833333,
                ..Crop::IDENTITY
            },
            ..AdjustmentModel::default()
        }
    }

    #[test]
    fn the_photo_sits_where_preview_fits_it_under_the_floating_chrome() {
        use raw_core::canvas::{CanvasZoomContext, Size};

        for (info, scale) in [(0.0, 1.0), (0.0, 2.0), (280.0, 1.0), (280.0, 2.0)] {
            let room = canvas_room(WINDOW, info, false);
            let frame = (WINDOW.0 - info, WINDOW.1);
            assert_eq!(
                room,
                Room {
                    left: 0.0,
                    top: 0.0,
                    width: frame.0,
                    height: frame.1
                }
            );
            let preview = CanvasZoomContext::new(
                Size::new(f64::from(frame.0), f64::from(frame.1)),
                Size::new(12288.0, 8192.0),
                f64::from(scale),
            );
            let fitted = preview.fit_scale() as f32 / scale;
            let (left, top, width, height) = drawn(&AdjustmentModel::default(), room, scale);
            assert!(
                (width - 12288.0 * fitted).abs() <= 1.0,
                "{width} at {info}, {scale}"
            );
            assert!((height - 8192.0 * fitted).abs() <= 1.0);
            assert!((left - (frame.0 - width) / 2.0).abs() <= 1.0);
            assert!((top - (frame.1 - height) / 2.0).abs() <= 1.0);
        }
    }

    #[test]
    fn a_cropped_photo_is_centred_in_the_same_frame() {
        let room = canvas_room(WINDOW, 0.0, false);
        for scale in [1.0, 2.0] {
            let (left, top, width, height) = drawn(&square(), room, scale);
            assert!((width - height).abs() <= 1.0, "a 1:1 crop draws square");
            assert!((height - room.height).abs() <= 1.0, "it fills the height");
            assert!(top.abs() <= 0.5);
            assert!((left + width / 2.0 - room.width / 2.0).abs() <= 1.0);
        }
    }

    #[test]
    fn the_crop_tool_insets_the_photo_clear_of_the_chrome() {
        let room = canvas_room(WINDOW, 0.0, true);
        assert_eq!(room.top, 76.0);
        assert_eq!(room.left, 32.0);
        assert_eq!(
            room.top + room.height,
            WINDOW.1 - crate::breadcrumb::HEIGHT - 32.0
        );
        assert_eq!(room.left + room.width, WINDOW.0 - controls_width() - 16.0);
        assert!(
            room.top > header_bottom(),
            "the top handles clear the header"
        );
    }

    #[test]
    fn a_window_too_small_for_the_chrome_keeps_a_room() {
        let room = canvas_room((100.0, 50.0), 280.0, true);
        assert_eq!((room.width, room.height), (1.0, 1.0));
    }
}
