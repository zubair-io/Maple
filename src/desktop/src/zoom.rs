//! Preview's zoom, as the Mac's `CanvasZoomHost` drives it: the shared raw-core zoom
//! model fed by the pointer, the wheel, the trackpad pinch and the View menu, and the
//! spring that settles the photo after a commanded move or a released gesture.
use std::time::{Duration, Instant};

use raw_core::canvas::{
    next_stop, CanvasZoomContext, CanvasZoomModel, DoubleTapBehavior, Point, Rect, Size,
    WheelIntent, ZoomStop,
};

/// The Mac's `CanvasSettleAnimation.duration`; the spring is within half a point of rest
/// by then.
const SETTLE: Duration = Duration::from_millis(350);

/// A line-based wheel notch counts as this many trackpad points, as on the Mac.
const POINTS_PER_LINE: f64 = 8.0;

/// What is drawn: real screen pixels per image pixel, and the pan in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub scale: f64,
    pub pan: Size,
}

impl Frame {
    fn drawable(self) -> bool {
        self.scale.is_finite() && self.scale > 0.0 && self.pan.is_finite()
    }
}

#[derive(Clone, Copy, Debug)]
struct Settle {
    from: Frame,
    to: Frame,
    start: Instant,
}

impl Settle {
    fn new(from: Frame, to: Frame, start: Instant) -> Option<Self> {
        let still = (from.scale / to.scale - 1.0).abs() < 1e-4
            && (from.pan.width - to.pan.width).abs() < 0.25
            && (from.pan.height - to.pan.height).abs() < 0.25;
        (from.drawable() && to.drawable() && !still).then_some(Self { from, to, start })
    }

    /// A critically damped spring, `1 − (1 + ωt)·e^(−ωt)`, ending exactly at 1.
    fn progress(&self, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= SETTLE {
            return 1.0;
        }
        let phase = 9.0 * elapsed.as_secs_f64() / SETTLE.as_secs_f64();
        1.0 - (1.0 + phase) * (-phase).exp()
    }

    /// The scale eases geometrically, an even zoom speed at every size, the pan linearly.
    fn shown(&self, now: Instant) -> Frame {
        let t = self.progress(now);
        let lerp = |from: f64, to: f64| from + (to - from) * t;
        Frame {
            scale: self.from.scale * (self.to.scale / self.from.scale).powf(t),
            pan: Size::new(
                lerp(self.from.pan.width, self.to.pan.width),
                lerp(self.from.pan.height, self.to.pan.height),
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Zoom {
    model: CanvasZoomModel,
    viewport: Size,
    display_scale: f64,
    image: Size,
    /// The image size is the still's, standing in until the photo's real size is read.
    provisional: bool,
    settle: Option<Settle>,
    drag_origin: Option<Point>,
    /// The pinch's cumulative magnification while one is live.
    pinch: Option<f64>,
}

impl Zoom {
    pub fn context(&self) -> CanvasZoomContext {
        CanvasZoomContext::new(self.viewport, self.image, self.display_scale)
    }

    /// A new photo opens at fit.
    pub fn reset(&mut self) {
        *self = Self {
            viewport: self.viewport,
            display_scale: self.display_scale,
            ..Self::default()
        };
    }

    pub fn set_viewport(&mut self, viewport: Size, display_scale: f64) {
        if viewport == self.viewport && display_scale == self.display_scale {
            return;
        }
        let previous = self.context();
        let rested = self.resting();
        self.viewport = viewport;
        self.display_scale = display_scale;
        self.model = if previous.geometry_known() {
            self.model.geometry_changed(&previous, &self.context())
        } else {
            self.model.reclamp_pan(&self.context())
        };
        self.retarget(rested);
    }

    /// The photo's oriented size; a `provisional` one is the still's, replaced without
    /// moving the photo on screen once the real size is known.
    pub fn set_image(&mut self, image: Size, provisional: bool) {
        if image == self.image || (provisional && !self.provisional && !self.image.is_zero()) {
            return;
        }
        let previous = self.context();
        let rested = self.resting();
        let resolves = self.provisional && !provisional;
        self.image = image;
        self.provisional = provisional;
        let context = self.context();
        self.model = match (previous.geometry_known(), resolves) {
            (true, true) => self.model.image_extent_resolved(&previous, &context),
            (true, false) => self.model.geometry_changed(&previous, &context),
            (false, _) => self.model.reclamp_pan(&context),
        };
        self.retarget(rested);
    }

    /// A settle running across a size change keeps drawing the same picture, now
    /// measured in the new size, and heads for where the model rests now.
    fn retarget(&mut self, rested: Frame) {
        let now = self.resting();
        if let Some(settle) = self.settle.as_mut() {
            settle.from.scale *= now.scale / rested.scale;
            settle.to = now;
        }
    }

    pub fn image(&self) -> Size {
        self.image
    }

    pub fn resting(&self) -> Frame {
        let (scale, pan) = self.model.shown_frame(&self.context());
        Frame { scale, pan }
    }

    pub fn shown(&self, now: Instant) -> Frame {
        self.settle
            .map_or_else(|| self.resting(), |settle| settle.shown(now))
    }

    /// True while a settle still moves the photo; a finished one is dropped.
    pub fn settling(&mut self, now: Instant) -> bool {
        if self
            .settle
            .is_some_and(|settle| settle.progress(now) >= 1.0)
        {
            self.settle = None;
        }
        self.settle.is_some()
    }

    /// The photo's rect at `frame`, in points from the viewport's top-left corner.
    pub fn image_rect(&self, frame: Frame) -> Option<Rect> {
        if self.image.is_zero() || self.display_scale <= 0.0 || !frame.drawable() {
            return None;
        }
        let width = self.image.width * frame.scale / self.display_scale;
        let height = self.image.height * frame.scale / self.display_scale;
        Some(Rect {
            x: (self.viewport.width - width) / 2.0 + frame.pan.width,
            y: (self.viewport.height - height) / 2.0 + frame.pan.height,
            width,
            height,
        })
    }

    pub fn is_zoomed_in(&self) -> bool {
        self.model.is_zoomed_in()
    }

    /// The part of the photo on screen at rest, in oriented image pixels.
    pub fn visible_source_rect(&self) -> Rect {
        self.context()
            .canvas_math(self.model.pixel_scale, self.model.pan_offset)
            .visible_source_rect()
    }

    /// Zoomed in past what a still of this long edge can show sharply, as the Mac's
    /// `showsMoreThanStill`.
    pub fn shows_more_than(&self, still_long_edge: u32) -> bool {
        let shown_long_edge = self.image.width.max(self.image.height) * self.resting().scale;
        self.is_zoomed_in() && still_long_edge > 0 && shown_long_edge > f64::from(still_long_edge)
    }

    /// The badge's percentage; `None` while the size is the still's stand-in, whose
    /// percentage would change when the real size lands.
    pub fn percent(&self, now: Instant) -> Option<i64> {
        (!self.provisional && !self.image.is_zero())
            .then(|| (self.shown(now).scale * 100.0).round() as i64)
    }

    pub fn next_stop(&self) -> ZoomStop {
        next_stop(
            self.model.current_stop(),
            CanvasZoomModel::badge_stops(&self.context()).as_slice(),
        )
    }

    /// A commanded move animates from what is on screen to where the model rests.
    fn command(
        &mut self,
        now: Instant,
        change: fn(CanvasZoomModel, &CanvasZoomContext) -> CanvasZoomModel,
    ) {
        let from = self.shown(now);
        self.model = change(self.model, &self.context());
        self.settle = Settle::new(from, self.resting(), now);
    }

    pub fn fit(&mut self, now: Instant) {
        self.command(now, |model, context| model.reset_to_fit(context));
    }

    pub fn actual_size(&mut self, now: Instant) {
        self.command(now, |model, context| model.zoom_to_scale(1.0, context));
    }

    pub fn zoom_in(&mut self, now: Instant) {
        self.command(now, |model, context| model.step_zoom_in(context));
    }

    pub fn zoom_out(&mut self, now: Instant) {
        self.command(now, |model, context| model.step_zoom_out(context));
    }

    pub fn advance(&mut self, now: Instant) {
        self.command(now, |model, context| model.advance_stop(context));
    }

    /// Fit ↔ 100%, zooming in about the click.
    pub fn double_click(&mut self, at: Point, now: Instant) {
        let from = self.shown(now);
        self.interrupt(now);
        self.model = self
            .model
            .double_tap(at, DoubleTapBehavior::ToggleFitAnd100, &self.context());
        self.settle = Settle::new(from, self.resting(), now);
    }

    /// A gesture that takes over a settle starts from what is on screen.
    fn interrupt(&mut self, now: Instant) {
        if let Some(settle) = self.settle.take() {
            let shown = settle.shown(now);
            self.model = self
                .model
                .hold_shown(shown.scale, shown.pan, &self.context());
        }
    }

    /// One wheel event, routed as on the Mac: the command modifier zooms about the
    /// pointer, a plain wheel pans a photo larger than the window. False leaves the
    /// event to the page.
    pub fn wheel(
        &mut self,
        delta: Size,
        precise: bool,
        command: bool,
        at: Point,
        now: Instant,
    ) -> bool {
        let factor = if precise { 1.0 } else { POINTS_PER_LINE };
        let context = self.context();
        match self.model.wheel_intent(command, &context) {
            WheelIntent::Zoom => {
                if delta.height != 0.0 {
                    self.interrupt(now);
                    self.model = self
                        .model
                        .wheel_zoom(delta.height * factor, at, &self.context());
                }
                true
            }
            WheelIntent::Pan => {
                self.interrupt(now);
                let delta = Size::new(delta.width * factor, delta.height * factor);
                self.model = self.model.wheel_pan(delta, &self.context());
                true
            }
            WheelIntent::Editing => false,
        }
    }

    pub fn drag_began(&mut self, at: Point, now: Instant) {
        self.interrupt(now);
        self.drag_origin = Some(at);
        self.model = self.model.drag_began();
    }

    pub fn dragging(&self) -> bool {
        self.drag_origin.is_some()
    }

    /// True when the drag moved the photo.
    pub fn drag_moved(&mut self, at: Point) -> bool {
        let Some(origin) = self.drag_origin else {
            return false;
        };
        let translation = Size::new(at.x - origin.x, at.y - origin.y);
        let (model, panned) = self.model.drag_changed(translation, &self.context());
        self.model = model;
        panned
    }

    pub fn drag_ended(&mut self, now: Instant) {
        if self.drag_origin.take().is_none() {
            return;
        }
        let shown = self.resting();
        self.model = self.model.drag_ended().0;
        self.settle = Settle::new(shown, self.resting(), now);
    }

    /// One pinch event; `delta` is this event's relative change in size.
    pub fn pinch(&mut self, delta: f64, at: Point, ended: bool, now: Instant) {
        if self.pinch.is_none() {
            self.interrupt(now);
        }
        let magnification = self.pinch.unwrap_or(1.0) * (1.0 + delta).max(0.01);
        let context = self.context();
        if ended {
            let shown = self.resting();
            self.pinch = None;
            self.model = self.model.pinch_ended(magnification, &context);
            self.settle = Settle::new(shown, self.resting(), now);
        } else {
            self.pinch = Some(magnification);
            self.model = self.model.pinch_changed(magnification, at, &context);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zoom() -> Zoom {
        let mut zoom = Zoom::default();
        zoom.set_viewport(Size::new(1000.0, 800.0), 2.0);
        zoom.set_image(Size::new(6000.0, 4000.0), false);
        zoom
    }

    #[test]
    fn a_photo_opens_at_fit_centred_in_the_window() {
        let zoom = zoom();
        let now = Instant::now();
        let rect = zoom.image_rect(zoom.shown(now)).unwrap();
        assert_eq!((rect.x, rect.width), (0.0, 1000.0));
        assert!((rect.y - (800.0 - 1000.0 * 4.0 / 6.0) / 2.0).abs() < 1e-9);
        assert_eq!(zoom.percent(now), Some(33));
        assert_eq!(zoom.next_stop(), ZoomStop::Fill);
    }

    #[test]
    fn actual_size_settles_on_one_image_pixel_per_screen_pixel() {
        let mut zoom = zoom();
        let start = Instant::now();
        zoom.actual_size(start);
        assert!(zoom.settling(start));
        assert!(zoom.shown(start + SETTLE / 4).scale < 1.0);
        let end = start + SETTLE;
        assert!(!zoom.settling(end));
        assert_eq!(zoom.percent(end), Some(100));
        assert!(zoom.shows_more_than(4096));
        assert!(!zoom.shows_more_than(6000));
        zoom.fit(end);
        assert!(!zoom.is_zoomed_in());
    }

    #[test]
    fn double_click_zooms_in_about_the_pointer_and_back_out() {
        let mut zoom = zoom();
        let now = Instant::now();
        zoom.double_click(Point::new(100.0, 400.0), now);
        let later = now + SETTLE;
        let visible = zoom.visible_source_rect();
        assert!(
            visible.x < 600.0,
            "the left edge stays in view: {visible:?}"
        );
        zoom.double_click(Point::new(100.0, 400.0), later);
        assert!(!zoom.is_zoomed_in());
    }

    #[test]
    fn a_plain_wheel_pans_only_when_zoomed_and_the_command_wheel_zooms() {
        let mut zoom = zoom();
        let now = Instant::now();
        let centre = Point::new(500.0, 400.0);
        assert!(!zoom.wheel(Size::new(0.0, 10.0), true, false, centre, now));
        assert!(zoom.wheel(Size::new(0.0, 40.0), true, true, centre, now));
        assert!(zoom.is_zoomed_in());
        let before = zoom.resting().pan;
        assert!(zoom.wheel(Size::new(0.0, 3.0), false, false, centre, now));
        assert_ne!(zoom.resting().pan, before);
    }

    #[test]
    fn a_drag_pans_the_zoomed_photo_and_a_pinch_zooms_it() {
        let mut zoom = zoom();
        let now = Instant::now();
        zoom.drag_began(Point::new(500.0, 400.0), now);
        assert!(!zoom.drag_moved(Point::new(520.0, 400.0)));
        zoom.drag_ended(now);
        zoom.actual_size(now);
        let later = now + SETTLE;
        zoom.drag_began(Point::new(500.0, 400.0), later);
        assert!(zoom.drag_moved(Point::new(520.0, 400.0)));
        zoom.drag_ended(later);
        assert_eq!(zoom.resting().pan.width, 20.0);
        zoom.fit(later);
        let centre = Point::new(500.0, 400.0);
        for _ in 0..10 {
            zoom.pinch(0.1, centre, false, later);
        }
        zoom.pinch(0.0, centre, true, later);
        assert!(zoom.is_zoomed_in());
    }

    #[test]
    fn the_real_size_replaces_the_stills_without_moving_the_photo() {
        let mut zoom = Zoom::default();
        zoom.set_viewport(Size::new(1000.0, 800.0), 1.0);
        zoom.set_image(Size::new(3000.0, 2000.0), true);
        let now = Instant::now();
        assert_eq!(zoom.percent(now), None);
        zoom.actual_size(now);
        let later = now + SETTLE;
        let before = zoom.image_rect(zoom.shown(later)).unwrap();
        zoom.set_image(Size::new(6000.0, 4000.0), false);
        let after = zoom.image_rect(zoom.shown(later)).unwrap();
        assert!((before.width - after.width).abs() < 1e-6);
        assert_eq!(zoom.percent(later), Some(50));
        zoom.set_image(Size::new(3000.0, 2000.0), true);
        assert_eq!(zoom.image(), Size::new(6000.0, 4000.0));
    }
}
