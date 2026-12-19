//! Zoom and pan in the editor, on the model Preview shares with the other apps
//! (raw-core's canvas zoom): the wheel, a pinch, a double-click between fit and 100 %,
//! the Zoom commands, and a drag or a scroll to pan once zoomed in. The photo is placed
//! in Preview's frame, so it can run under the floating chrome or shrink clear of it.
//!
//! A gesture moves the frame on screen; once it rests, frames are developed for the
//! size the photo is drawn at, up to `DEVELOP_PIXELS`; `detail` draws the part on screen
//! sharp over them from 100 % up.
use std::time::{Duration, Instant};

use gpui::{
    prelude::*, Context, MouseButton, MouseDownEvent, MouseMoveEvent, PinchEvent, ScrollEvent,
    Task, TouchPhase, Window,
};
use raw_core::{
    canvas::{
        CanvasZoomContext, CanvasZoomModel, DoubleTapBehavior, DragIntent, Insets, Size,
        WheelIntent,
    },
    stages::crop::CropPresentation,
};

use super::room::Room;
use crate::{
    app::Browser,
    zoom::{note_input, point, Input, Wheel, WheelReader},
};

/// The most pixels a zoomed frame is developed at. The whole photo is developed, into
/// an RGBA f32 buffer the GPU binds whole, and every device binds at least 128 MiB.
const DEVELOP_PIXELS: f64 = (128 * 1024 * 1024 / 16) as f64;

/// How long the zoom rests before frames are developed for it.
const SETTLE: Duration = Duration::from_millis(200);

#[derive(Default)]
pub struct EditorZoom {
    pub model: CanvasZoomModel,
    last_context: Option<CanvasZoomContext>,
    drag_from: Option<gpui::Point<gpui::Pixels>>,
    magnification: f64,
    wheel: WheelReader,
    /// The canvas frames are developed for while zoomed, in device pixels.
    developed: Option<(u32, u32)>,
    settling: Option<Task<()>>,
}

impl EditorZoom {
    pub(crate) fn context(&self) -> Option<CanvasZoomContext> {
        self.last_context
    }

    /// The zoom and its geometry while no drag or pinch is moving the photo.
    pub(super) fn resting(&self) -> Option<(CanvasZoomModel, CanvasZoomContext)> {
        let still = self.drag_from.is_none()
            && self.magnification == 0.0
            && self.model.pinch_start_scale.is_none();
        self.last_context
            .filter(|_| still)
            .map(|context| (self.model, context))
    }
}

/// Where a zoomed photo's box sits: its size, and its top-left from the room's, in
/// device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub canvas: (u32, u32),
    pub offset: (f64, f64),
}

/// `None` at fit, where the photo is placed as it always was.
pub fn placement(model: &CanvasZoomModel, context: &CanvasZoomContext) -> Option<Placement> {
    if model.pixel_scale == 0.0 {
        return None;
    }
    let frame = context.display_frame_in_points(context.effective_scale(model.pixel_scale))?;
    let (viewport, scale) = (context.viewport_points(), context.display_scale());
    Some(Placement {
        canvas: (
            (frame.width * scale).round().max(1.0) as u32,
            (frame.height * scale).round().max(1.0) as u32,
        ),
        offset: (
            ((viewport.width - frame.width) / 2.0 + model.pan_offset.width) * scale,
            ((viewport.height - frame.height) / 2.0 + model.pan_offset.height) * scale,
        ),
    })
}

/// The canvas to develop for a photo drawn at `canvas`: the same, or the same shape
/// held to `DEVELOP_PIXELS`.
fn develop_canvas(canvas: (u32, u32)) -> (u32, u32) {
    let pixels = f64::from(canvas.0) * f64::from(canvas.1);
    if pixels <= DEVELOP_PIXELS {
        return canvas;
    }
    let held =
        |edge: u32| ((f64::from(edge) * (DEVELOP_PIXELS / pixels).sqrt()).floor() as u32).max(1);
    (held(canvas.0), held(canvas.1))
}

impl Browser {
    /// The zoom's geometry: the photo as cropped, in the whole window, fitted to `room`
    /// (Preview's frame). `None` in the crop tool, which always shows the whole photo,
    /// and until the photo is open.
    pub(crate) fn editor_zoom_context(
        &self,
        room: Room,
        window: &Window,
    ) -> Option<CanvasZoomContext> {
        let editor = self.editor.as_ref().filter(|editor| !editor.cropping())?;
        let session = editor.session()?;
        let (width, height) = session.source.display;
        let (width, height) =
            CropPresentation::new(&session.document.model.crop, width, height).dims;
        let viewport = window.viewport_size();
        let viewport = Size::new(
            f64::from(f32::from(viewport.width)),
            f64::from(f32::from(viewport.height)),
        );
        let context = CanvasZoomContext::new(
            viewport,
            Size::new(f64::from(width), f64::from(height)),
            f64::from(window.scale_factor()),
        );
        Some(context.with_insets(Insets {
            right: viewport.width - f64::from(room.width),
            ..Insets::ZERO
        }))
    }

    /// Carries the zoom across a resize or a new crop, and gives the photo's placement
    /// and the canvas to develop for. `None` at fit.
    pub(crate) fn editor_zoom_frame(
        &mut self,
        room: Room,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<(Placement, (u32, u32))> {
        let context = self.editor_zoom_context(room, window);
        let zoom = &mut self.editor.as_mut()?.zoom;
        let Some(context) = context else {
            *zoom = EditorZoom::default();
            return None;
        };
        let reframed = zoom
            .last_context
            .is_some_and(|previous| previous != context);
        if let Some(previous) = zoom.last_context.filter(|_| reframed) {
            zoom.model = zoom.model.geometry_changed(&previous, &context);
        }
        zoom.last_context = Some(context);
        let placed = placement(&zoom.model, &context)?;
        let developed = zoom.developed;
        if reframed || developed.is_none() {
            self.settle_editor_zoom(window, cx);
        }
        Some((
            placed,
            developed.unwrap_or_else(|| room.pixels(window.scale_factor())),
        ))
    }

    /// Develops for the zoom once it has rested.
    fn settle_editor_zoom(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        editor.zoom.settling = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |this, cx| {
                let Some(zoom) = this.editor.as_mut().map(|editor| &mut editor.zoom) else {
                    return;
                };
                zoom.developed = zoom
                    .last_context
                    .and_then(|context| placement(&zoom.model, &context))
                    .map(|placed| develop_canvas(placed.canvas));
                cx.notify();
            });
        }));
    }

    pub(crate) fn editor_zoom_with(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        step: impl FnOnce(CanvasZoomModel, &CanvasZoomContext) -> CanvasZoomModel,
    ) {
        let Some(context) = self
            .editor
            .as_ref()
            .and_then(|editor| editor.zoom.last_context)
        else {
            return;
        };
        if let Some(editor) = self.editor.as_mut() {
            editor.zoom.model = step(editor.zoom.model, &context);
        }
        self.settle_editor_zoom(window, cx);
        cx.notify();
    }

    pub(crate) fn editor_zoom_input(
        &self,
        element: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        element
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    let picked = this.editor.as_mut().is_some_and(|editor| {
                        editor.pick_at(event.position) || editor.range_pick_at(event.position)
                    });
                    if picked {
                        cx.notify();
                        return;
                    }
                    if event.click_count == 2 {
                        let location = point(event.position);
                        this.editor_zoom_with(window, cx, |model, context| {
                            model.double_tap(location, DoubleTapBehavior::ToggleFitAnd100, context)
                        });
                        return;
                    }
                    let Some(zoom) = this.editor.as_mut().map(|editor| &mut editor.zoom) else {
                        return;
                    };
                    let pans = zoom
                        .last_context
                        .is_some_and(|context| zoom.model.drag_intent(&context) == DragIntent::Pan);
                    if pans {
                        zoom.drag_from = Some(event.position);
                        zoom.model = zoom.model.drag_began();
                    }
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                let Some(zoom) = this.editor.as_mut().map(|editor| &mut editor.zoom) else {
                    return;
                };
                let wheel = zoom.wheel.read(event, Instant::now());
                let (zooms, location) = (matches!(wheel, Wheel::Zoom(_)), point(event.position));
                this.editor_zoom_with(window, cx, |model, context| {
                    match (model.wheel_intent(zooms, context), wheel) {
                        (WheelIntent::Zoom, Wheel::Zoom(y)) if y != 0.0 => {
                            model.wheel_zoom(f64::from(y), location, context)
                        }
                        (WheelIntent::Pan, Wheel::Pan(x, y)) => {
                            model.wheel_pan(Size::new(f64::from(x), f64::from(y)), context)
                        }
                        _ => model,
                    }
                });
                cx.stop_propagation();
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, window, cx| {
                note_input(Input::Pinch);
                this.editor_pinch(event, window, cx);
            }))
    }

    pub(crate) fn editor_pinch(
        &mut self,
        event: &PinchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(zoom) = self.editor.as_mut().map(|editor| &mut editor.zoom) else {
            return;
        };
        let restarted = event.phase == TouchPhase::Started || zoom.magnification <= 0.0;
        let before = if restarted { 1.0 } else { zoom.magnification };
        let magnification = before * (1.0 + f64::from(event.delta));
        let ended = event.phase == TouchPhase::Ended;
        zoom.magnification = if ended { 0.0 } else { magnification };
        let location = point(event.position);
        self.editor_zoom_with(window, cx, |model, context| {
            // A pinch the platform cancelled never sent its end; settle it first.
            let model = if restarted {
                model.pinch_cancelled(context)
            } else {
                model
            };
            if ended {
                model.pinch_ended(magnification, context)
            } else {
                model.pinch_changed(magnification, location, context)
            }
        });
    }

    /// Follows a pan anywhere in the window, over the header, rail and controls too.
    pub(crate) fn pan_editor(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(from) = self
            .editor
            .as_ref()
            .and_then(|editor| editor.zoom.drag_from)
        else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.end_editor_pan(window, cx);
            return;
        }
        let translation = Size::new(
            f64::from(f32::from(event.position.x - from.x)),
            f64::from(f32::from(event.position.y - from.y)),
        );
        self.editor_zoom_with(window, cx, |model, context| {
            model.drag_changed(translation, context).0
        });
    }

    pub(crate) fn end_editor_pan(&mut self, window: &Window, cx: &mut Context<Self>) {
        let dragging = self
            .editor
            .as_mut()
            .is_some_and(|editor| editor.zoom.drag_from.take().is_some());
        if dragging {
            self.editor_zoom_with(window, cx, |model, _| model.drag_ended().0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> CanvasZoomContext {
        CanvasZoomContext::new(Size::new(1200.0, 800.0), Size::new(6000.0, 4000.0), 2.0)
    }

    #[test]
    fn at_fit_the_photo_is_placed_as_it_always_was() {
        assert_eq!(placement(&CanvasZoomModel::default(), &context()), None);
    }

    #[test]
    fn at_actual_size_the_box_is_the_photos_pixels_centred_on_the_room() {
        let context = context();
        let model = CanvasZoomModel::default().zoom_to_scale(1.0, &context);
        let placed = placement(&model, &context).unwrap();
        assert_eq!(placed.canvas, (6000, 4000));
        assert_eq!(placed.offset, (-1800.0, -1200.0));
    }

    #[test]
    fn a_pan_moves_the_box_by_its_points_in_device_pixels() {
        let context = context();
        let zoomed = CanvasZoomModel::default().zoom_to_scale(1.0, &context);
        let panned = zoomed.wheel_pan(Size::new(100.0, -50.0), &context);
        let (rest, moved) = (
            placement(&zoomed, &context).unwrap(),
            placement(&panned, &context).unwrap(),
        );
        let pan = panned.pan_offset;
        assert_ne!(pan, zoomed.pan_offset);
        assert_eq!(moved.offset.0 - rest.offset.0, pan.width * 2.0);
        assert_eq!(moved.offset.1 - rest.offset.1, pan.height * 2.0);
    }

    #[test]
    fn the_fit_frame_keeps_clear_of_previews_info_pane_and_a_zoom_can_cover_it() {
        let window = context();
        let context = window.with_insets(Insets {
            right: 280.0,
            ..Insets::ZERO
        });
        let fitted = CanvasZoomModel::default();
        assert!(context.effective_scale(fitted.pixel_scale) < window.fit_scale());
        let zoomed = fitted.zoom_to_scale(1.0, &context);
        let placed = placement(&zoomed, &context).unwrap();
        assert_eq!(placed.offset.0, (1200.0 - 280.0 - 3000.0) / 2.0 * 2.0);
        assert!(placed.offset.0 + f64::from(placed.canvas.0) > 1200.0 * 2.0);
    }

    #[test]
    fn a_zoom_past_what_every_gpu_binds_develops_the_same_shape_smaller() {
        assert_eq!(develop_canvas((3000, 2000)), (3000, 2000));
        let (width, height) = develop_canvas((6000, 4000));
        assert!(f64::from(width) * f64::from(height) <= DEVELOP_PIXELS);
        assert!((f64::from(width) / f64::from(height) - 1.5).abs() < 0.001);
        assert!(width > 3500);
    }
}
