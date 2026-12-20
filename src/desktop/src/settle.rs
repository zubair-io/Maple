//! The shared core's eased settle (`raw_core::canvas::settle_frame`) on this app's
//! clock: a zoom that lands somewhere new is committed at once, and the picture then
//! moves there from what was on screen. A pure function of time, so whoever
//! interrupts it can read exactly what is showing.
use std::time::Instant;

use raw_core::canvas::{settle_frame, settle_moves};

pub use raw_core::canvas::SettleFrame as Frame;

#[derive(Clone, Copy, Debug)]
pub struct Settle {
    from: Frame,
    to: Frame,
    start: Instant,
}

impl Settle {
    /// `None` when there is nothing to animate: the frames match, or one can't be drawn.
    pub fn new(from: Frame, to: Frame, start: Instant) -> Option<Self> {
        settle_moves(from, to).then_some(Self { from, to, start })
    }

    /// What is on screen at `now`, or `None` once the picture has arrived.
    pub fn shown(&self, now: Instant) -> Option<Frame> {
        let seconds = now.saturating_duration_since(self.start).as_secs_f64();
        settle_frame(self.from, self.to, seconds)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use raw_core::canvas::{Size, SETTLE_SECONDS};

    use super::*;

    fn frame(scale: f64, x: f64) -> Frame {
        Frame {
            scale,
            pan: Size::new(x, 0.0),
        }
    }

    #[test]
    fn a_settle_runs_on_the_clock_from_the_shown_frame_to_its_end() {
        let start = Instant::now();
        let settle = Settle::new(frame(0.25, 0.0), frame(1.0, 40.0), start).expect("a move");
        assert_eq!(settle.shown(start), Some(frame(0.25, 0.0)));
        let end = start + Duration::from_secs_f64(SETTLE_SECONDS);
        assert_eq!(settle.shown(end), None);
        assert!(Settle::new(frame(1.0, 10.0), frame(1.0, 10.0), start).is_none());
    }
}
