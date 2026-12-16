//! The Mac's `CanvasSettleAnimation`: a zoom that lands somewhere new is committed at
//! once, and the picture then moves there from what was on screen. A pure function of
//! time, so whoever interrupts it can read exactly what is showing.
use std::time::{Duration, Instant};

use raw_core::canvas::Size;

/// `CanvasSettleAnimation.duration`; the spring is within half a point of rest by then.
const DURATION: Duration = Duration::from_millis(350);
/// Critically damped: `(1 + ωt)·e^(−ωt)` is about 0.1 % at `DURATION` with ω = 9 / duration.
const RATE: f64 = 9.0;

/// A zoom as drawn: real pixels per image pixel, and the pan in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub scale: f64,
    pub pan: Size,
}

impl Frame {
    fn drawable(self) -> bool {
        self.scale.is_finite()
            && self.scale > 0.0
            && self.pan.width.is_finite()
            && self.pan.height.is_finite()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Settle {
    from: Frame,
    to: Frame,
    start: Instant,
}

impl Settle {
    /// `None` when there is nothing to animate: the frames match, or one can't be drawn.
    pub fn new(from: Frame, to: Frame, start: Instant) -> Option<Self> {
        let still = (from.scale / to.scale - 1.0).abs() < 1e-4
            && (from.pan.width - to.pan.width).abs() < 0.25
            && (from.pan.height - to.pan.height).abs() < 0.25;
        (from.drawable() && to.drawable() && !still).then_some(Self { from, to, start })
    }

    fn progress(&self, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= DURATION {
            return 1.0;
        }
        let phase = RATE * elapsed.as_secs_f64() / DURATION.as_secs_f64();
        1.0 - (1.0 + phase) * (-phase).exp()
    }

    /// What is on screen at `now`, or `None` once the picture has arrived. The scale
    /// eases geometrically, an even zoom speed at every size; the pan linearly.
    pub fn shown(&self, now: Instant) -> Option<Frame> {
        let t = self.progress(now);
        let lerp = |from: f64, to: f64| from + (to - from) * t;
        (t < 1.0).then(|| Frame {
            scale: self.from.scale * (self.to.scale / self.from.scale).powf(t),
            pan: Size::new(
                lerp(self.from.pan.width, self.to.pan.width),
                lerp(self.from.pan.height, self.to.pan.height),
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(scale: f64, x: f64) -> Frame {
        Frame {
            scale,
            pan: Size::new(x, 0.0),
        }
    }

    #[test]
    fn a_settle_starts_on_the_shown_frame_and_ends_on_the_target() {
        let start = Instant::now();
        let settle = Settle::new(frame(0.25, 0.0), frame(1.0, 40.0), start).expect("a move");

        assert_eq!(settle.shown(start), Some(frame(0.25, 0.0)));
        assert_eq!(settle.shown(start + DURATION), None);
    }

    #[test]
    fn the_scale_eases_geometrically_and_never_overshoots() {
        let start = Instant::now();
        let settle = Settle::new(frame(0.25, 0.0), frame(1.0, 40.0), start).expect("a move");
        let frames: Vec<Frame> = (1..35)
            .filter_map(|step| settle.shown(start + Duration::from_millis(step * 10)))
            .collect();

        assert!(frames.windows(2).all(|pair| pair[0].scale < pair[1].scale));
        assert!(frames
            .iter()
            .all(|shown| shown.scale < 1.0 && shown.pan.width < 40.0));
        let halfway = frames
            .iter()
            .find(|shown| shown.pan.width >= 20.0)
            .expect("the pan passes its midpoint");
        assert!((halfway.scale - 0.5).abs() < 0.05);
    }

    #[test]
    fn matching_or_undrawable_frames_do_not_animate() {
        let now = Instant::now();
        assert!(Settle::new(frame(1.0, 10.0), frame(1.00001, 10.1), now).is_none());
        assert!(Settle::new(frame(0.0, 0.0), frame(1.0, 0.0), now).is_none());
        assert!(Settle::new(frame(1.0, f64::NAN), frame(1.0, 0.0), now).is_none());
    }
}
