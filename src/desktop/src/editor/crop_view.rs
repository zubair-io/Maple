//! The crop overlay over the canvas, as the Mac's CropOverlay: the dimmed photo outside
//! the crop, the frame, the rule-of-thirds grid and the corner dots, painted from the
//! primitives raw-core's overlay renderer builds for every platform, with an accessible
//! element over each handle. A press on a handle or inside the crop starts a gesture;
//! the editor's pointer moves and release carry it, as they do the sliders.
use gpui::{
    accesskit::Role, canvas, div, point, prelude::*, px, size, AnyElement, Bounds, Context,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Rgba, SharedString,
};
use raw_core::canvas::{
    crop_handle_centers, crop_overlay, CanvasOverlay, CropHandle, CropOverlayInput, Point, Rect,
    Size, CROP_HANDLE_TOLERANCE, CROP_OVERLAY_OVERSCAN, OVERLAY_KIND_DISC, OVERLAY_KIND_FILL,
    OVERLAY_KIND_FILL_OUTSIDE,
};

use super::crop::{angle_at, Held};
use crate::app::Browser;

/// One painted shape, in overlay-surface points: a rect, rounded into a disc when
/// `radius` is half its side, in straight (not premultiplied) RGBA.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub rect: Rect,
    pub colour: [f32; 4],
    pub radius: f64,
}

/// The overlay's primitives as rects GPUI can paint: the mask outside the crop becomes
/// the four bands around it, and the empty ones are dropped.
pub fn patches(overlay: &CanvasOverlay) -> Vec<Patch> {
    overlay
        .active()
        .iter()
        .flat_map(|primitive| {
            let colour = straight(primitive.color);
            let [x0, y0, x1, y1] = primitive.rect.map(f64::from);
            let [cx0, cy0, cx1, cy1] = primitive.clip.map(f64::from);
            let rects = match primitive.kind {
                OVERLAY_KIND_FILL => vec![(edges(x0, y0, x1, y1), 0.0)],
                OVERLAY_KIND_FILL_OUTSIDE => vec![
                    (edges(cx0, cy0, cx1, y0), 0.0),
                    (edges(cx0, y1, cx1, cy1), 0.0),
                    (edges(cx0, y0, x0, y1), 0.0),
                    (edges(x1, y0, cx1, y1), 0.0),
                ],
                OVERLAY_KIND_DISC => vec![(Rect::new(x0 - x1, y0 - x1, 2.0 * x1, 2.0 * x1), x1)],
                _ => Vec::new(),
            };
            rects
                .into_iter()
                .filter(|(rect, _)| rect.width > 0.0 && rect.height > 0.0)
                .map(move |(rect, radius)| Patch {
                    rect,
                    colour,
                    radius,
                })
        })
        .collect()
}

fn edges(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

fn straight([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    if a > 0.0 {
        [r / a, g / a, b / a, a]
    } else {
        [0.0; 4]
    }
}

/// The Mac's handle names, which end each handle's identifier, and their labels.
fn handle_name(handle: CropHandle) -> (&'static str, &'static str) {
    match handle {
        CropHandle::TopLeft => ("tl", "Top-left crop handle"),
        CropHandle::TopRight => ("tr", "Top-right crop handle"),
        CropHandle::BottomLeft => ("bl", "Bottom-left crop handle"),
        CropHandle::BottomRight => ("br", "Bottom-right crop handle"),
        CropHandle::Top => ("t", "Top crop edge"),
        CropHandle::Bottom => ("b", "Bottom crop edge"),
        CropHandle::Left => ("l", "Left crop edge"),
        CropHandle::Right => ("r", "Right crop edge"),
        CropHandle::Move => ("move", "Crop area"),
    }
}

fn extent(bounds: Bounds<Pixels>) -> Size {
    Size::new(
        f64::from(f32::from(bounds.size.width)),
        f64::from(f32::from(bounds.size.height)),
    )
}

/// A window position in the coordinates of `bounds`, and their size.
fn local(position: gpui::Point<Pixels>, bounds: Bounds<Pixels>) -> (Point, Size) {
    (
        Point::new(
            f64::from(f32::from(position.x - bounds.origin.x)),
            f64::from(f32::from(position.y - bounds.origin.y)),
        ),
        extent(bounds),
    )
}

/// The angle under a window `x` on the straighten track.
pub(super) fn track_angle(x: Pixels, track: Bounds<Pixels>) -> f64 {
    let across = f32::from(x - track.origin.x) / f32::from(track.size.width).max(1.0);
    angle_at(f64::from(across))
}

impl Browser {
    /// The overlay over a canvas `room` points in size, while the crop tool is open.
    pub(super) fn crop_layer(&self, room: Size, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref()?;
        let tool = editor.crop.as_ref()?;
        let input = CropOverlayInput {
            crop: editor.crop_edges()?,
            viewport: room,
            image: editor.crop_image()?,
            pixel_scale: 1.0,
            active: match editor.crop_held() {
                Some(Held::Handle { handle, .. }) => Some(handle),
                _ => None,
            },
        };
        let places = tool.places.clone();
        let grab = CROP_HANDLE_TOLERANCE as f32;
        let surface = canvas(
            move |bounds, _, _| places.borrow_mut().overlay = Some(bounds),
            move |bounds: Bounds<Pixels>, _, window, _| {
                let inset = px(CROP_OVERLAY_OVERSCAN as f32);
                let origin = point(bounds.origin.x - inset, bounds.origin.y - inset);
                let viewport = extent(bounds);
                for patch in patches(&crop_overlay(CropOverlayInput { viewport, ..input })) {
                    let [r, g, b, a] = patch.colour;
                    let at = |value: f64| px(value as f32);
                    let shape = Bounds::new(
                        origin + point(at(patch.rect.x), at(patch.rect.y)),
                        size(at(patch.rect.width), at(patch.rect.height)),
                    );
                    window.paint_quad(
                        gpui::fill(shape, Rgba { r, g, b, a }).corner_radii(at(patch.radius)),
                    );
                }
            },
        )
        .absolute()
        .left(px(grab))
        .top(px(grab))
        .w(px(room.width as f32))
        .h(px(room.height as f32));
        let handles = crop_handle_centers(input).map(|(handle, centre)| {
            let (name, label) = handle_name(handle);
            div()
                .id(SharedString::from(format!("editor-crop-handle-{name}")))
                .role(Role::Group)
                .aria_label(label)
                .absolute()
                .left(px(centre.x as f32))
                .top(px(centre.y as f32))
                .size(px(grab * 2.0))
        });
        // The overlay reaches a grab radius past the photo, so a press just outside an
        // edge that fills the room still lands on it and grabs that edge's handle.
        Some(
            div()
                .id("editor-crop-overlay")
                .role(Role::Group)
                .aria_label("Crop and straighten")
                .absolute()
                .top(px(-grab))
                .left(px(-grab))
                .w(px(room.width as f32 + 2.0 * grab))
                .h(px(room.height as f32 + 2.0 * grab))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.press_crop_at(event.position, cx)
                    }),
                )
                .child(surface)
                .children(handles)
                .into_any_element(),
        )
    }

    fn press_crop_at(&mut self, position: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let Some(overlay) = editor
            .crop
            .as_ref()
            .and_then(|tool| tool.places.borrow().overlay)
        else {
            return;
        };
        let (point, viewport) = local(position, overlay);
        if editor.press_crop(point, viewport) {
            cx.notify();
        }
    }

    /// Carries a crop gesture to the pointer; a move with the button up ends it.
    pub(super) fn drag_crop(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let (Some(held), Some(places)) = (
            editor.crop_held(),
            editor.crop.as_ref().map(|tool| tool.places.clone()),
        ) else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            editor.release_crop();
            cx.notify();
            return;
        }
        let places = places.borrow();
        match (held, places.overlay, places.track) {
            (Held::Straighten, _, Some(track)) => {
                editor.drag_straighten_to(track_angle(event.position.x, track))
            }
            (Held::Handle { .. }, Some(overlay), _) => {
                let (point, viewport) = local(event.position, overlay);
                editor.drag_crop_to(point, viewport);
            }
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn release_crop_gesture(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self
            .editor
            .as_mut()
            .filter(|editor| editor.crop_held().is_some())
        {
            editor.release_crop();
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use raw_core::canvas::{fit_footprint, CropEdges, CROP_MASK_ALPHA};

    use super::*;

    #[test]
    fn the_mask_covers_exactly_the_photo_outside_the_crop() {
        let crop = CropEdges {
            top: 0.25,
            left: 0.25,
            bottom: 0.75,
            right: 0.75,
            angle: 0.0,
        };
        let (viewport, image) = (Size::new(400.0, 300.0), Size::new(3000.0, 2000.0));
        let overlay = crop_overlay(CropOverlayInput {
            crop,
            viewport,
            image,
            pixel_scale: 1.0,
            active: None,
        });
        let footprint = fit_footprint(viewport, image);
        let masked: f64 = patches(&overlay)
            .iter()
            .filter(|patch| (patch.colour[3] - CROP_MASK_ALPHA).abs() < 1e-6)
            .map(|patch| patch.rect.width * patch.rect.height)
            .sum();
        let photo = footprint.width * footprint.height;
        assert!((masked - photo * 0.75).abs() < 0.01, "{masked} of {photo}");
        let dots: Vec<_> = patches(&overlay)
            .into_iter()
            .filter(|patch| patch.radius > 0.0)
            .collect();
        assert_eq!(dots.len(), 4, "a dot on each corner");
        assert_eq!(dots[0].colour, [1.0; 4], "opaque white");
        let first = dots[0].rect;
        let inset = CROP_OVERLAY_OVERSCAN;
        assert!(
            (first.x + first.width / 2.0 - (footprint.x + inset + footprint.width / 4.0)).abs()
                < 1e-6
        );
    }

    #[test]
    fn nothing_but_the_grid_lines_paints_inside_the_crop() {
        let crop = CropEdges {
            top: 0.0,
            left: 1.0 / 6.0,
            bottom: 1.0,
            right: 5.0 / 6.0,
            angle: 0.0,
        };
        let (viewport, image) = (Size::new(900.0, 900.0), Size::new(3000.0, 2000.0));
        let input = CropOverlayInput {
            crop,
            viewport,
            image,
            pixel_scale: 1.0,
            active: None,
        };
        let footprint = fit_footprint(viewport, image);
        let inset = CROP_OVERLAY_OVERSCAN;
        let inside = Rect::new(
            footprint.x + inset + footprint.width * crop.left + 8.0,
            footprint.y + inset + footprint.height * crop.top + 8.0,
            footprint.width * (crop.right - crop.left) - 16.0,
            footprint.height * (crop.bottom - crop.top) - 16.0,
        );
        let covered: f64 = patches(&crop_overlay(input))
            .iter()
            .map(|patch| {
                let width = (patch.rect.x + patch.rect.width).min(inside.x + inside.width)
                    - patch.rect.x.max(inside.x);
                let height = (patch.rect.y + patch.rect.height).min(inside.y + inside.height)
                    - patch.rect.y.max(inside.y);
                if width > 0.0 && height > 0.0 {
                    assert!(width.min(height) <= 2.0, "{patch:?} fills the crop");
                    width * height
                } else {
                    0.0
                }
            })
            .sum();
        assert!(covered < inside.width * inside.height * 0.01, "{covered}");
    }

    #[test]
    fn a_full_frame_crop_draws_no_mask() {
        let overlay = crop_overlay(CropOverlayInput {
            crop: CropEdges::full_frame(0.0),
            viewport: Size::new(400.0, 300.0),
            image: Size::new(400.0, 300.0),
            pixel_scale: 1.0,
            active: None,
        });
        let mask = [0.0, 0.0, 0.0, CROP_MASK_ALPHA];
        assert!(patches(&overlay).iter().all(|patch| patch.colour != mask));
        assert_eq!(patches(&overlay).len(), 4 + 4 + 4, "frame, grid and dots");
    }

    #[test]
    fn premultiplied_colours_become_straight() {
        assert_eq!(straight([0.5, 0.5, 0.5, 0.5]), [1.0, 1.0, 1.0, 0.5]);
        assert_eq!(straight([0.0; 4]), [0.0; 4]);
    }

    #[test]
    fn each_handle_takes_the_macs_identifier() {
        assert_eq!(handle_name(CropHandle::TopLeft).0, "tl");
        assert_eq!(handle_name(CropHandle::Right), ("r", "Right crop edge"));
    }

    #[test]
    fn the_track_maps_its_ends_to_the_straighten_limits() {
        let track = Bounds::new(point(px(100.0), px(0.0)), size(px(200.0), px(20.0)));
        assert_eq!(track_angle(px(100.0), track), -45.0);
        assert_eq!(track_angle(px(200.0), track), 0.0);
        assert_eq!(track_angle(px(400.0), track), 45.0);
    }
}
