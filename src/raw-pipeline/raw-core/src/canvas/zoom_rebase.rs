//! Re-capturing a live pinch when the fingers taking part change (#5732).
//!
//! A platform pinch keeps reporting after one finger lifts (or lands again):
//! its centroid jumps to the remaining finger and its cumulative
//! magnification can step, though the user did not zoom or pan. Fed straight
//! into `pinch_changed`, that jump moves the image by half the finger spread
//! as the fingers come off the glass. `pinch_rebased` re-anchors the gesture
//! so the new input reproduces the view the last frame showed, and later
//! frames continue from it.

use super::geometry::{Point, Size};
use super::zoom::CanvasZoomModel;
use super::zoom_context::CanvasZoomContext;
use super::zoom_rules::live_pinch_range;

impl CanvasZoomModel {
    /// The fingers of a live pinch changed. `shown_magnification` at
    /// `shown_location` is the input of the last frame on screen;
    /// `magnification` and `location` are the gesture's input now. Returns a
    /// model whose next `pinch_changed(magnification, location)` lands on the
    /// shown scale and pan. The committed scale and pan are left untouched,
    /// so a host that freezes the frame during a pinch keeps it frozen. Not a
    /// pinch, or non-finite or non-positive input: unchanged.
    #[must_use]
    pub fn pinch_rebased(
        self,
        shown_magnification: f64,
        shown_location: Point,
        magnification: f64,
        location: Point,
        context: &CanvasZoomContext,
    ) -> Self {
        let is_valid = |m: f64| m.is_finite() && m > 0.0;
        if self.pinch_start_scale.is_none()
            || !is_valid(shown_magnification)
            || !is_valid(magnification)
            || !shown_location.is_finite()
            || !location.is_finite()
        {
            return self;
        }
        let shown = self.pinch_changed(shown_magnification, shown_location, context);
        if let Some(start) = self.pinch_start_scale {
            let (floor, _) = live_pinch_range(start, context.fit_scale(), context.fill_scale());
            if shown.pixel_scale < floor {
                return self.rebased_past_the_floor(start, shown, magnification, location, context);
            }
        }
        Self {
            pinch_last_magnification: magnification,
            pinch_last_centroid: location,
            ..self
        }
        .recaptured_pinch(
            context.effective_scale(shown.pixel_scale),
            shown.pan_offset,
            context,
        )
    }

    /// A rebase while the pinch is stretched past its floor keeps the start
    /// scale, so the stretch keeps its resistance and the release still
    /// springs back: the magnification baseline moves instead, and the start
    /// pan and centroid are re-chosen so the next frame frames `shown`. The
    /// start pan keeps the old one's excess over the pan range, so the
    /// rebase never widens how far the image may be dragged.
    fn rebased_past_the_floor(
        self,
        start: f64,
        shown: Self,
        magnification: f64,
        location: Point,
        context: &CanvasZoomContext,
    ) -> Self {
        let shown_ratio = shown.pinch_last_magnification / self.start_magnification();
        let half = context.viewport_points();
        let back = start / shown.pixel_scale;
        let anchored = Size::new(
            location.x
                - half.width / 2.0
                - (location.x - half.width / 2.0 - shown.pan_offset.width) * back,
            location.y
                - half.height / 2.0
                - (location.y - half.height / 2.0 - shown.pan_offset.height) * back,
        );
        let held = context.pinch_clamped_pan(self.pinch_start_pan, start);
        let in_range = context.pinch_clamped_pan(anchored, start);
        let start_pan = Size::new(
            in_range.width + self.pinch_start_pan.width - held.width,
            in_range.height + self.pinch_start_pan.height - held.height,
        );
        Self {
            pinch_start_magnification: magnification / shown_ratio,
            pinch_start_centroid: Point::new(
                location.x + start_pan.width - anchored.width,
                location.y + start_pan.height - anchored.height,
            ),
            pinch_start_pan: start_pan,
            pinch_last_magnification: magnification,
            pinch_last_centroid: location,
            ..self
        }
    }
}

#[cfg(test)]
#[path = "zoom_rebase_tests.rs"]
mod tests;
