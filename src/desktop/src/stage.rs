//! Preview's photo canvas, as the Mac's `PreviewCanvasPage`: the still drawn at the zoom
//! model's frame, a native-resolution patch over it once zoomed past the still, the zoom
//! badge, and the pointer, wheel, pinch and menu input that drive the zoom.
use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    accesskit::Role, canvas, div, img, point, prelude::*, px, AnyElement, Bounds, ClickEvent,
    Context, Div, FontWeight, ImageSource, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, PinchEvent, ScrollDelta, ScrollEvent, Task, TouchPhase, Window,
};
use image::{imageops, DynamicImage, RgbImage};
use raw_core::canvas::{
    detail_rect, patch_rect, published_patch_covers, Point, Rect, Size, ZoomStop,
    REFINE_DEBOUNCE_MS,
};

use crate::{
    app::{free, Browser, Mode, Preview},
    commands::{ActualSize, ZoomIn, ZoomOut, ZoomToFit},
    culling,
    pixels::{self, Pixels},
    zoom::Zoom,
};

/// The Mac's display tier: the still is asked for at the screen's resolution, within the
/// sizes the sources cache (#5432).
pub fn display_tier(long_edge_px: f32) -> u32 {
    (long_edge_px.round().max(0.0) as u32).clamp(2048, 4096)
}

/// The detail patch stays inside every renderer's texture limit (wgpu's default is 8,192).
const PATCH_EDGE: u32 = 8192;

enum Source {
    None,
    Loading {
        photo: usize,
        _read: Task<()>,
    },
    Ready(usize, Arc<RgbImage>),
    /// The photo has no more pixels than its still.
    Unusable(usize),
}

impl Source {
    fn photo(&self) -> Option<usize> {
        match self {
            Source::None => None,
            Source::Loading { photo, .. } | Source::Ready(photo, _) | Source::Unusable(photo) => {
                Some(*photo)
            }
        }
    }
}

pub struct PreviewCanvas {
    pub zoom: Zoom,
    /// The stage's bounds in the window, measured as it paints.
    bounds: Rc<Cell<Bounds<gpui::Pixels>>>,
    source: Source,
    /// A native-resolution patch: its rect in oriented image pixels, and its pixels.
    patch: Option<(Rect, Pixels)>,
    patching: Option<(Rect, Task<()>)>,
}

impl Default for PreviewCanvas {
    fn default() -> Self {
        Self {
            zoom: Zoom::default(),
            bounds: Rc::default(),
            source: Source::None,
            patch: None,
            patching: None,
        }
    }
}

impl PreviewCanvas {
    /// A new photo opens at fit, without the last one's detail.
    pub fn reset(&mut self, window: &mut Window) {
        self.zoom.reset();
        self.source = Source::None;
        self.patching = None;
        self.drop_patch(window);
    }

    fn drop_patch(&mut self, window: &mut Window) {
        if let Some((_, patch)) = self.patch.take() {
            free(window, [patch.image]);
        }
    }

    fn local(&self, position: gpui::Point<gpui::Pixels>) -> Point {
        let origin = self.bounds.get().origin;
        Point::new(
            f64::from(f32::from(position.x - origin.x)),
            f64::from(f32::from(position.y - origin.y)),
        )
    }
}

/// The source's pixels inside `wanted` (oriented image pixels of an image `image` in
/// size), and the rect they really cover once rounded out to whole source pixels.
fn crop(source: &RgbImage, wanted: Rect, image: Size) -> Option<(Rect, Pixels)> {
    let x_scale = f64::from(source.width()) / image.width;
    let y_scale = f64::from(source.height()) / image.height;
    let clamp = |value: f64, limit: u32| value.max(0.0).min(f64::from(limit)) as u32;
    let left = clamp((wanted.x * x_scale).floor(), source.width());
    let top = clamp((wanted.y * y_scale).floor(), source.height());
    let right = clamp((wanted.max_x() * x_scale).ceil(), source.width());
    let bottom = clamp((wanted.max_y() * y_scale).ceil(), source.height());
    if right <= left || bottom <= top {
        return None;
    }
    let cut = imageops::crop_imm(source, left, top, right - left, bottom - top).to_image();
    let fitted = raw_core::preview::resize_long_edge(DynamicImage::ImageRgb8(cut), PATCH_EDGE);
    let covered = Rect {
        x: f64::from(left) / x_scale,
        y: f64::from(top) / y_scale,
        width: f64::from(right - left) / x_scale,
        height: f64::from(bottom - top) / y_scale,
    };
    Some((covered, pixels::gpu_ready(fitted)))
}

fn badge_title(stop: ZoomStop) -> &'static str {
    match stop {
        ZoomStop::Fit => "Zoom to Fit",
        ZoomStop::Fill => "Zoom to Fill",
        ZoomStop::ActualSize => "Actual Size",
    }
}

impl Browser {
    pub(crate) fn zoom_actions(&self, root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(Self::zooming::<ZoomToFit>(cx, Zoom::fit))
            .on_action(Self::zooming::<ActualSize>(cx, Zoom::actual_size))
            .on_action(Self::zooming::<ZoomIn>(cx, Zoom::zoom_in))
            .on_action(Self::zooming::<ZoomOut>(cx, Zoom::zoom_out))
    }

    fn zooming<A: 'static>(
        cx: &mut Context<Self>,
        change: fn(&mut Zoom, Instant),
    ) -> impl Fn(&A, &mut Window, &mut gpui::App) + use<A> {
        let browser = cx.entity().downgrade();
        move |_: &A, _: &mut Window, cx: &mut gpui::App| {
            let _ = browser.update(cx, |this, cx| {
                if this.mode == Mode::Preview {
                    change(&mut this.canvas.zoom, Instant::now());
                    cx.notify();
                }
            });
        }
    }

    /// The photo's size for the zoom: the real one once its headers are read, the still's
    /// until then.
    fn size_the_zoom(&mut self, window: &Window) {
        let bounds = self.canvas.bounds.get();
        self.canvas.zoom.set_viewport(
            Size::new(
                f64::from(f32::from(bounds.size.width)),
                f64::from(f32::from(bounds.size.height)),
            ),
            f64::from(window.scale_factor()),
        );
        let Preview::Ready(index, still) = &self.preview else {
            return;
        };
        let real = self
            .facts
            .as_ref()
            .filter(|(facts_for, _)| facts_for == index)
            .and_then(|(_, facts)| facts.size);
        let (width, height, provisional) = match real {
            Some((width, height)) => (width, height, false),
            None => (still.width, still.height, true),
        };
        self.canvas
            .zoom
            .set_image(Size::new(f64::from(width), f64::from(height)), provisional);
    }

    /// Past the still's resolution the photo is read at its own size once, and the part
    /// on screen (plus a pan margin) is cut from it after the zoom rests for a moment.
    fn want_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Preview::Ready(index, still) = &self.preview else {
            return;
        };
        let (index, still_long_edge) = (*index, still.width.max(still.height));
        let zoom = &self.canvas.zoom;
        if !zoom.shows_more_than(still_long_edge) {
            self.canvas.patching = None;
            self.canvas.drop_patch(window);
            return;
        }
        if zoom.dragging() {
            return;
        }
        if self.canvas.source.photo() != Some(index) {
            let Some(photo) = self.photos.get(index).cloned() else {
                return;
            };
            let read = cx
                .background_executor()
                .spawn(async move { pixels::full_size(&photo) });
            let task = cx.spawn_in(window, async move |this, cx| {
                let read = read.await;
                let _ = this.update(cx, |this, cx| {
                    if this.canvas.source.photo() != Some(index) {
                        return;
                    }
                    this.canvas.source = match read {
                        Ok(full) if full.width().max(full.height()) > still_long_edge => {
                            Source::Ready(index, Arc::new(full))
                        }
                        _ => Source::Unusable(index),
                    };
                    cx.notify();
                });
            });
            self.canvas.source = Source::Loading {
                photo: index,
                _read: task,
            };
            return;
        }
        let Source::Ready(_, source) = &self.canvas.source else {
            return;
        };
        let image = zoom.image();
        let visible = zoom.visible_source_rect();
        let published = self.canvas.patching.as_ref().map(|(rect, _)| *rect).or(self
            .canvas
            .patch
            .as_ref()
            .map(|(rect, _)| *rect));
        if published_patch_covers(published, detail_rect(visible, image)) {
            return;
        }
        let wanted = patch_rect(visible, image);
        let source = source.clone();
        let executor = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            executor
                .timer(Duration::from_millis(REFINE_DEBOUNCE_MS))
                .await;
            let cut = executor
                .spawn(async move { crop(&source, wanted, image) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let current = this.canvas.patching.as_ref().map(|(rect, _)| *rect);
                if current != Some(wanted) {
                    return;
                }
                this.canvas.patching = None;
                this.canvas.drop_patch(window);
                this.canvas.patch = cut;
                cx.notify();
            });
        });
        self.canvas.patching = Some((wanted, task));
    }

    pub(crate) fn photo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let now = Instant::now();
        self.size_the_zoom(window);
        if self.canvas.zoom.settling(now) {
            window.request_animation_frame();
        }
        self.want_detail(window, cx);
        let zoom = self.canvas.zoom;
        let frame = zoom.image_rect(zoom.shown(now));
        let placed = |element: gpui::Img, rect: Rect| {
            element
                .absolute()
                .left(px(rect.x as f32))
                .top(px(rect.y as f32))
                .w(px(rect.width as f32))
                .h(px(rect.height as f32))
                .object_fit(ObjectFit::Fill)
        };
        let caption = |index: usize| {
            self.photos
                .get(index)
                .map(|photo| culling::spoken(&photo.name, self.culling.get(index)))
                .unwrap_or_default()
        };
        let (layers, label): (Vec<AnyElement>, String) = match (&self.preview, frame) {
            (Preview::Ready(index, still), Some(frame)) => {
                let image = zoom.image();
                let patch = self.canvas.patch.as_ref().map(|(rect, patch)| {
                    let (x_scale, y_scale) =
                        (frame.width / image.width, frame.height / image.height);
                    let on_screen = Rect {
                        x: frame.x + rect.x * x_scale,
                        y: frame.y + rect.y * y_scale,
                        width: rect.width * x_scale,
                        height: rect.height * y_scale,
                    };
                    placed(img(ImageSource::Render(patch.image.clone())), on_screen)
                        .into_any_element()
                });
                let still = placed(img(ImageSource::Render(still.image.clone())), frame);
                (
                    std::iter::once(still.into_any_element())
                        .chain(patch)
                        .collect(),
                    caption(*index),
                )
            }
            (Preview::Failed(index, error), _) => (
                vec![div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(self.theme.ink_muted)
                    .child(error.clone())
                    .into_any_element()],
                caption(*index),
            ),
            (Preview::Loading(index) | Preview::Ready(index, _), _) => {
                (Vec::new(), caption(*index))
            }
            (Preview::Empty, _) => (Vec::new(), String::new()),
        };
        let bounds = self.canvas.bounds.clone();
        let measure = canvas(
            move |measured, _, _| measured,
            move |measured, _, window, _| {
                if bounds.replace(measured) != measured {
                    window.refresh();
                }
            },
        )
        .absolute()
        .size_full();
        div()
            .id("preview-photo")
            .role(Role::Image)
            .aria_label(label)
            .absolute()
            .inset_0()
            .overflow_hidden()
            .child(measure)
            .children(layers)
            .child(self.zoom_badge(cx))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::canvas_mouse_down))
            .on_mouse_move(cx.listener(Self::canvas_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::canvas_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::canvas_mouse_up))
            .on_scroll(cx.listener(Self::canvas_wheel))
            .on_pinch(cx.listener(Self::canvas_pinch))
            .into_any_element()
    }

    /// Pinned to the bottom-leading corner, as the Mac's `CanvasZoomBadge`.
    fn zoom_badge(&self, cx: &mut Context<Self>) -> AnyElement {
        let zoom = self.canvas.zoom;
        let percent = zoom.percent(Instant::now());
        let next = badge_title(zoom.next_stop());
        let radius = raw_core::ui_tokens::RADIUS_TOKENS
            .iter()
            .find(|token| token.name == "xs")
            .map_or(4.0, |token| token.px as f32);
        div()
            .id("canvas-zoom-indicator")
            .role(Role::Button)
            .aria_label(next)
            .absolute()
            .left(px(8.0))
            .bottom(px(8.0))
            .min_w(px(44.0))
            .min_h(px(44.0))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .when(percent.is_some(), |badge| badge.cursor_pointer())
            .child(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(radius))
                    .bg(gpui::black().opacity(0.55))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(gpui::white())
                    .child(
                        percent
                            .map_or_else(|| "\u{2013}".to_owned(), |percent| format!("{percent}%")),
                    ),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                if this.canvas.zoom.percent(Instant::now()).is_some() {
                    this.canvas.zoom.advance(Instant::now());
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn canvas_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.canvas.local(event.position);
        let now = Instant::now();
        if event.click_count == 2 {
            self.canvas.zoom.double_click(at, now);
        } else {
            self.canvas.zoom.drag_began(at, now);
        }
        cx.notify();
    }

    fn canvas_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.canvas.zoom.dragging() {
            return;
        }
        if !event.dragging() {
            self.canvas.zoom.drag_ended(Instant::now());
            cx.notify();
            return;
        }
        if self
            .canvas
            .zoom
            .drag_moved(self.canvas.local(event.position))
        {
            cx.notify();
        }
    }

    fn canvas_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.canvas.zoom.dragging() {
            self.canvas.zoom.drag_ended(Instant::now());
            cx.notify();
        }
    }

    fn canvas_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (delta, precise) = match event.delta {
            ScrollDelta::Pixels(delta) => (point(f32::from(delta.x), f32::from(delta.y)), true),
            ScrollDelta::Lines(delta) => (delta, false),
        };
        let consumed = self.canvas.zoom.wheel(
            Size::new(f64::from(delta.x), f64::from(delta.y)),
            precise,
            event.modifiers.secondary(cx),
            self.canvas.local(event.position),
            Instant::now(),
        );
        if consumed {
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn canvas_pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ended = matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled);
        self.canvas.zoom.pinch(
            f64::from(event.delta),
            self.canvas.local(event.position),
            ended,
            Instant::now(),
        );
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_still_is_asked_for_at_screen_resolution_within_the_cached_sizes() {
        assert_eq!(display_tier(1440.0), 2048);
        assert_eq!(display_tier(2880.0), 2880);
        assert_eq!(display_tier(5120.0), 4096);
    }

    #[test]
    fn a_patch_is_cut_from_the_source_at_the_sources_own_scale() {
        let source = RgbImage::from_pixel(3000, 2000, image::Rgb([10, 20, 30]));
        let wanted = Rect {
            x: 1000.5,
            y: 500.0,
            width: 1000.0,
            height: 800.0,
        };
        let (covered, patch) = crop(&source, wanted, Size::new(6000.0, 4000.0)).unwrap();
        assert_eq!((patch.width, patch.height), (501, 400));
        assert_eq!(covered.x, 1000.0);
        assert!(covered.contains_rect(wanted) || covered.max_x() >= wanted.max_x());
        assert!(crop(
            &source,
            Rect {
                x: 7000.0,
                y: 0.0,
                width: 10.0,
                height: 10.0
            },
            Size::new(6000.0, 4000.0)
        )
        .is_none());
    }
}
