//! Preview's zoom, driven by the same model the Apple app uses (raw-core's canvas zoom):
//! the badge cycling fit → fill → 100%, ⌘0 / ⌘1 / ⌘= / ⌘-, double-click between fit and
//! 100%, pinch, ⌘-scroll to zoom, and scroll or drag to pan once zoomed in.
use gpui::{
    div, img, prelude::*, px, AnyElement, Context, ImageSource, MouseButton, MouseDownEvent,
    MouseMoveEvent, ObjectFit, PinchEvent, RenderImage, ScrollEvent, TouchPhase, Window,
};
use raw_core::canvas::{
    CanvasZoomContext, CanvasZoomModel, DoubleTapBehavior, Point, Size, WheelIntent,
};
use std::{sync::Arc, time::Instant};

use crate::{
    app::{free, Browser, Mode, Preview},
    commands::{ActualSize, ToggleInfo, ZoomIn, ZoomOut, ZoomToFit},
    pixels,
    settle::{Frame, Settle},
};

/// The Mac's refine debounce: detail is made once the view has been still this long.
const DETAIL_SETTLE: std::time::Duration = std::time::Duration::from_millis(150);

#[derive(Default)]
pub struct Zoom {
    pub model: CanvasZoomModel,
    /// The photo's oriented size in pixels, from its header; zoom waits for it, as the
    /// Mac's does, so 100% never means 100% of a stand-in.
    pub native: Option<(f32, f32)>,
    /// The geometry the model last resolved against, to carry it across a resize, the
    /// Info panel opening, or the real size arriving.
    last_context: Option<CanvasZoomContext>,
    drag_from: Option<gpui::Point<gpui::Pixels>>,
    magnification: f64,
    wheel: WheelReader,
    /// The sharp part of the photo on screen, over the fitted image: its region in the
    /// photo's pixels, and the pixels.
    pub detail: Option<((f64, f64, f64, f64), pixels::Pixels)>,
    full: pixels::FullImage,
    detail_task: Option<gpui::Task<()>>,
    /// The move from the frame last shown to where the model now rests.
    settle: Option<Settle>,
}

impl Zoom {
    /// Back to fit for another photo. Hands back the sharp region's image, which the window
    /// must free.
    pub fn reset(&mut self, native: Option<(f32, f32)>) -> Option<Arc<RenderImage>> {
        let detail = self.detail.take().map(|(_, pixels)| pixels.image);
        *self = Self {
            native,
            ..Self::default()
        };
        detail
    }

    /// Drops the full-size read kept for zooming, so the next one reads the photo again.
    pub(crate) fn forget_full(&self) {
        if let Ok(mut held) = self.full.lock() {
            *held = None;
        }
    }
}

pub(crate) fn point(position: gpui::Point<gpui::Pixels>) -> Point {
    Point::new(
        f64::from(f32::from(position.x)),
        f64::from(f32::from(position.y)),
    )
}

/// The percentage the badge shows, from real pixels per image pixel.
pub fn percent_label(effective_scale: f64) -> String {
    format!("{}%", (effective_scale * 100.0).round() as i64)
}

impl Browser {
    pub(crate) fn zoom_context(&self, window: &Window) -> CanvasZoomContext {
        let viewport = window.viewport_size();
        let panel = if self.viewer.info_open {
            crate::info_panel::PANEL_WIDTH
        } else {
            0.0
        };
        let (width, height) = self.viewer.zoom.native.unwrap_or_default();
        CanvasZoomContext::new(
            Size::new(
                f64::from(f32::from(viewport.width) - panel),
                f64::from(f32::from(viewport.height)),
            ),
            Size::new(f64::from(width), f64::from(height)),
            f64::from(window.scale_factor()),
        )
    }

    /// What a change of screen leaves behind: the grid's coast, which would land as one jump
    /// when the grid ticks again, and Preview's zoom with its full-size decode.
    pub(crate) fn switching_to(&mut self, mode: Mode) {
        match mode {
            Mode::Browse | Mode::Edit => {
                self.viewer.swipe = Default::default();
                let ahead = self.viewer.ahead.forget();
                self.viewer.released.extend(ahead);
                let released = self.viewer.zoom.reset(None);
                self.viewer.released.extend(released);
            }
            Mode::Preview => {
                self.fling.cancel();
                self.glide.cancel();
            }
        }
    }

    /// Zoom works once the photo and its real size are both in, as on the Mac.
    pub(crate) fn zoom_ready(&self) -> bool {
        self.viewer.zoom.native.is_some() && matches!(self.preview, Preview::Ready(..))
    }

    /// Carries the model across a change of viewport or the arrival of the photo's size;
    /// a photo whose size changes, as a developed crop does, starts again at fit.
    pub(crate) fn follow_geometry(&mut self, window: &Window, cx: &mut Context<Self>) {
        let context = self.zoom_context(window);
        let zoom = &mut self.viewer.zoom;
        if let Some(previous) = zoom.last_context.filter(|previous| *previous != context) {
            let extent_arrived = previous.native_image_size() != context.native_image_size();
            let resized = extent_arrived && previous.native_image_size().width > 0.0;
            zoom.model = if resized {
                Default::default()
            } else if extent_arrived {
                zoom.model.image_extent_resolved(&previous, &context)
            } else {
                zoom.model.geometry_changed(&previous, &context)
            };
            zoom.last_context = Some(context);
            zoom.settle = None;
            self.ensure_detail(&context, window, cx);
            return;
        }
        zoom.last_context = Some(context);
    }

    /// Where the model rests: its scale in real pixels per image pixel, and its pan.
    fn resting(&self, context: &CanvasZoomContext) -> Frame {
        let model = self.viewer.zoom.model;
        Frame {
            scale: context.effective_scale(model.pixel_scale),
            pan: model.pan_offset,
        }
    }

    /// A finger moves the photo directly: the model changes and the picture follows at once.
    fn zoom_with(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        step: impl FnOnce(CanvasZoomModel, &CanvasZoomContext) -> CanvasZoomModel,
    ) {
        if !self.zoom_ready() {
            return;
        }
        let context = self.zoom_context(window);
        self.viewer.zoom.model = step(self.viewer.zoom.model, &context);
        self.viewer.zoom.settle = None;
        self.ensure_detail(&context, window, cx);
        cx.notify();
    }

    /// Anything else that lands the zoom somewhere new (a command, a double-click, a
    /// release onto a detent) commits it and settles the picture from what was shown.
    fn zoom_to(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        step: impl FnOnce(CanvasZoomModel, &CanvasZoomContext) -> CanvasZoomModel,
    ) {
        if self.mode == Mode::Edit {
            return self.editor_zoom_with(window, cx, step);
        }
        if !self.zoom_ready() {
            return;
        }
        let context = self.zoom_context(window);
        let now = Instant::now();
        let from = self
            .viewer
            .zoom
            .settle
            .and_then(|settle| settle.shown(now))
            .unwrap_or_else(|| self.resting(&context));
        self.viewer.zoom.model = step(self.viewer.zoom.model, &context);
        self.viewer.zoom.settle = Settle::new(from, self.resting(&context), now);
        self.ensure_detail(&context, window, cx);
        cx.notify();
    }

    /// Makes the sharp region again after the photo under it changed.
    pub(crate) fn refresh_zoom_detail(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.zoom_ready() {
            let context = self.zoom_context(window);
            self.ensure_detail(&context, window, cx);
        }
    }

    /// Once zoomed in past what the fitted image holds, makes the part on screen at the
    /// size it is drawn and lays it over the photo, as the Mac's native-detail pass does.
    /// Waits for the view to settle, so a pinch or a drag doesn't decode every frame.
    fn ensure_detail(
        &mut self,
        context: &CanvasZoomContext,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let (Preview::Ready(index, shown), Some(native)) = (&self.preview, self.viewer.zoom.native)
        else {
            return;
        };
        let (index, shown_width) = (*index, shown.width);
        let model = self.viewer.zoom.model;
        if let Some((_, stale)) = self.viewer.zoom.detail.take() {
            self.viewer.released.push(stale.image);
        }
        self.viewer.zoom.detail_task = None;
        let scale = context.effective_scale(model.pixel_scale);
        let held = f64::from(shown_width) / f64::from(native.0).max(1.0);
        if !model.is_zoomed_in() || model.pinch_start_scale.is_some() || held >= scale {
            return;
        }
        let rect = context
            .canvas_math(model.pixel_scale, model.pan_offset)
            .visible_source_rect();
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let Some(photo) = self.photos.get(index).cloned() else {
            return;
        };
        let region = (rect.x, rect.y, rect.width, rect.height);
        let detail_scale = scale.min(1.0);
        let out = (
            (rect.width * detail_scale).ceil() as u32,
            (rect.height * detail_scale).ceil() as u32,
        );
        let executor = cx.background_executor().clone();
        let full = self.viewer.zoom.full.clone();
        let edited = self.shows_edit(index);
        let view = (model.pixel_scale, model.pan_offset);
        self.viewer.zoom.detail_task = Some(cx.spawn_in(window, async move |this, cx| {
            executor.timer(DETAIL_SETTLE).await;
            let produced = executor
                .spawn(async move {
                    let photo = (&photo, edited);
                    pixels::produce_region(photo, &full, region, native, out, shown_width)
                })
                .await;
            let Ok(pixels) = produced else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let current = matches!(&this.preview, Preview::Ready(shown, _) if *shown == index);
                let model = this.viewer.zoom.model;
                if !current || (model.pixel_scale, model.pan_offset) != view {
                    free(window, [pixels.image]);
                    return;
                }
                if let Some((_, previous)) = this.viewer.zoom.detail.replace((region, pixels)) {
                    free(window, [previous.image]);
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn zoom_to_fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_to(window, cx, |model, context| model.reset_to_fit(context));
    }

    pub(crate) fn zoom_to_actual(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_to(window, cx, |model, context| {
            model.zoom_to_scale(1.0, context)
        });
    }

    pub(crate) fn zoom_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_to(window, cx, |model, context| model.step_zoom_in(context));
    }

    pub(crate) fn zoom_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_to(window, cx, |model, context| model.step_zoom_out(context));
    }

    /// The photo, fitted or placed at the model's scale and pan, with its input handlers.
    pub(crate) fn zoomed_photo(&self, image: Arc<RenderImage>, window: &Window) -> AnyElement {
        let context = self.zoom_context(window);
        let model = self.viewer.zoom.model;
        let native_width = self.viewer.zoom.native.map_or(1.0, |(width, _)| width);
        let now = Instant::now();
        let moving = self.viewer.zoom.settle.and_then(|settle| settle.shown(now));
        if moving.is_some() {
            window.request_animation_frame();
        }
        let rests_zoomed = model.is_zoomed_in() && self.viewer.zoom.native.is_some();
        let shown = moving.or_else(|| rests_zoomed.then(|| self.resting(&context)));
        let frame = shown.and_then(|shown| {
            let size = context.display_frame_in_points(shown.scale)?;
            Some((size, shown.pan))
        });
        let photo = img(ImageSource::Render(image));
        let placed = match frame {
            // Laid out in flow, an image takes its own aspect ratio from its width and a
            // tall photo runs past the bottom; pinned to the stage it is fitted inside it.
            None => photo
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            Some((frame, pan)) => {
                // A pull shrinks the stage this is drawn in (`swiped_stage`), so it all scales.
                let s = f64::from(self.swiped(window).scale());
                let scaled = |size: Size| Size::new(size.width * s, size.height * s);
                let (frame, pan) = (scaled(frame), scaled(pan));
                let viewport = scaled(context.viewport_points());
                let left = (viewport.width - frame.width) / 2.0 + pan.width;
                let top = (viewport.height - frame.height) / 2.0 + pan.height;
                let points_per_pixel = frame.width / f64::from(native_width);
                let sharp =
                    self.viewer
                        .zoom
                        .detail
                        .as_ref()
                        .map(|((x, y, width, height), pixels)| {
                            img(ImageSource::Render(pixels.image.clone()))
                                .absolute()
                                .left(px((left + x * points_per_pixel) as f32))
                                .top(px((top + y * points_per_pixel) as f32))
                                .w(px((width * points_per_pixel) as f32))
                                .h(px((height * points_per_pixel) as f32))
                                .object_fit(ObjectFit::Fill)
                        });
                div()
                    .size_full()
                    .child(
                        photo
                            .absolute()
                            .left(px(left as f32))
                            .top(px(top as f32))
                            .w(px(frame.width as f32))
                            .h(px(frame.height as f32))
                            .object_fit(ObjectFit::Fill),
                    )
                    .children(sharp)
                    .into_any_element()
            }
        };
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .child(placed)
            .into_any_element()
    }

    /// The Zoom keys size the grid's tiles in Browse and zoom the photo everywhere else.
    pub(crate) fn zoom_actions(&self, root: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        if self.mode == Mode::Browse {
            return root
                .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.step_tile_size(true, cx)))
                .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.step_tile_size(false, cx)));
        }
        root.on_action(cx.listener(|this, _: &ToggleInfo, _, cx| this.toggle_info(cx)))
            .on_action(cx.listener(|this, _: &ZoomToFit, w, cx| this.zoom_to_fit(w, cx)))
            .on_action(cx.listener(|this, _: &ActualSize, w, cx| this.zoom_to_actual(w, cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, w, cx| this.zoom_in(w, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, w, cx| this.zoom_out(w, cx)))
    }

    pub(crate) fn zoom_input(
        &self,
        element: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        element
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if event.click_count == 2 {
                        let location = point(event.position);
                        this.zoom_to(window, cx, |model, context| {
                            model.double_tap(location, DoubleTapBehavior::ToggleFitAnd100, context)
                        });
                    } else {
                        // A drag whose release was lost restarts from the frame on screen.
                        this.viewer.zoom.drag_from = Some(event.position);
                        this.viewer.zoom.model = this.viewer.zoom.model.drag_began();
                    }
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                if !this.zoom_ready() {
                    return;
                }
                let wheel = this.viewer.zoom.wheel.read(event, Instant::now());
                let context = this.zoom_context(window);
                let model = this.viewer.zoom.model;
                let zooms = matches!(wheel, Wheel::Zoom(_));
                this.viewer.zoom.model = match (model.wheel_intent(zooms, &context), wheel) {
                    (WheelIntent::Zoom, Wheel::Zoom(y)) if y != 0.0 => {
                        model.wheel_zoom(f64::from(y), point(event.position), &context)
                    }
                    (WheelIntent::Pan, Wheel::Pan(x, y)) => {
                        model.wheel_pan(Size::new(f64::from(x), f64::from(y)), &context)
                    }
                    _ => return,
                };
                this.viewer.zoom.settle = None;
                this.ensure_detail(&context, window, cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, window, cx| {
                note_input(Input::Pinch);
                this.preview_pinch(event, window, cx);
            }))
    }

    pub(crate) fn preview_pinch(
        &mut self,
        event: &PinchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.zoom_ready() {
            return;
        }
        let context = self.zoom_context(window);
        let zoom = &mut self.viewer.zoom;
        if event.phase == TouchPhase::Started || zoom.magnification <= 0.0 {
            // A pinch the platform cancelled never sent its end; settle it first.
            zoom.model = zoom.model.pinch_cancelled(&context);
            zoom.magnification = 1.0;
        }
        zoom.magnification *= 1.0 + f64::from(event.delta);
        let magnification = zoom.magnification;
        if event.phase == TouchPhase::Ended {
            zoom.magnification = 0.0;
            self.zoom_to(window, cx, |model, context| {
                model.pinch_ended(magnification, context)
            });
        } else {
            let location = point(event.position);
            self.zoom_with(window, cx, |model, context| {
                model.pinch_changed(magnification, location, context)
            });
        }
    }

    /// Follows a pan anywhere in the window, so it keeps going over the header, rail and panel.
    pub(crate) fn pan_preview(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(from) = self.viewer.zoom.drag_from else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.swipe_released(window, cx);
            self.viewer.zoom.drag_from = None;
            self.viewer.zoom.model = self.viewer.zoom.model.drag_ended().0;
            return;
        }
        let translation = Size::new(
            f64::from(f32::from(event.position.x - from.x)),
            f64::from(f32::from(event.position.y - from.y)),
        );
        let pans = self.viewer.zoom.model.can_pan(&self.zoom_context(window));
        if self.swipe_moved(translation, pans, cx) {
            return;
        }
        self.zoom_with(window, cx, |model, context| {
            model.drag_changed(translation, context).0
        });
    }

    pub(crate) fn end_preview_pan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.viewer.zoom.drag_from.take().is_none() {
            return;
        }
        if self.swipe_released(window, cx) {
            self.viewer.zoom.model = self.viewer.zoom.model.drag_ended().0;
        } else if self.zoom_ready() {
            self.zoom_to(window, cx, |model, _| model.drag_ended().0);
        } else {
            self.viewer.zoom.model = self.viewer.zoom.model.drag_ended().0;
        }
    }

    pub(crate) fn zoom_badge(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let edited = self
            .editor
            .as_ref()
            .filter(|_| self.mode == Mode::Edit)
            .map(|editor| (editor.zoom.model, editor.zoom.context()));
        let (model, context, ready) = match edited {
            Some((model, Some(context))) => (model, context, true),
            Some((model, None)) => (model, self.zoom_context(window), false),
            None => (
                self.viewer.zoom.model,
                self.zoom_context(window),
                self.zoom_ready(),
            ),
        };
        let label = if ready {
            percent_label(context.effective_scale(model.pixel_scale))
        } else {
            "\u{2013}".to_owned()
        };
        let next = raw_core::canvas::next_stop(
            model.current_stop(),
            CanvasZoomModel::badge_stops(&context).as_slice(),
        );
        let action = match next {
            raw_core::canvas::ZoomStop::Fit => "Zoom to Fit",
            raw_core::canvas::ZoomStop::Fill => "Zoom to Fill",
            raw_core::canvas::ZoomStop::ActualSize => "Actual Size",
        };
        let corner = div().absolute().left(px(8.0));
        // Preview's bar holds the photo's name at the bottom left, and a narrow editor's
        // tool rail lies there.
        let foot_taken = self.mode == Mode::Preview || self.editor_rail_at_foot(window);
        let corner = if foot_taken {
            corner.top(px(8.0 + crate::title_row::TRAFFIC_LIGHTS_CLEARANCE))
        } else {
            corner.bottom(px(crate::breadcrumb::HEIGHT))
        };
        corner.child(
            div()
                .id("canvas-zoom-indicator")
                .role(gpui::accesskit::Role::Button)
                .aria_label(action)
                .min_w(px(44.0))
                .min_h(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .when(ready, |badge| badge.cursor_pointer())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.zoom_to(window, cx, |model, context| model.advance_stop(context))
                }))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(4.0))
                        .bg(gpui::black().opacity(0.55))
                        .text_color(gpui::white())
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_size(px(10.0))
                        .child(label),
                ),
        )
    }
}

mod wheel;
pub(crate) use wheel::{note_input, Input, Wheel, WheelReader};

#[cfg(test)]
mod tests;
