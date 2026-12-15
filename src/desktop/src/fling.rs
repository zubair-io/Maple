//! Trackpad momentum for the grid. In a GPUI window macOS ends a flick's
//! momentum the moment it starts (one empty momentum event, then the end), so
//! the list stops dead when the fingers lift. This carries the release speed
//! on and lets it decay the way a native list coasts. When the system does
//! deliver real momentum events, the first one cancels this glide and the
//! system drives the scroll instead.
use std::{collections::VecDeque, time::Instant};

use gpui::TouchPhase;

/// UIKit's `UIScrollView.DecelerationRate.normal`: the glide keeps this share
/// of its speed every millisecond, so it travels about half a second's worth
/// of the release speed and fades out over roughly two seconds.
const DECELERATION_PER_MS: f32 = 0.998;
/// Android's VelocityTracker: speed is measured over the last 100 ms of
/// movement, and fingers that paused 40 ms before lifting count as stopped.
const HORIZON_SECONDS: f32 = 0.1;
const STOPPED_SECONDS: f32 = 0.04;
/// Android's ViewConfiguration fling limits, in pixels per second.
const MIN_FLING_PX_PER_S: f32 = 50.0;
const MAX_FLING_PX_PER_S: f32 = 8000.0;
const AT_REST_PX_PER_S: f32 = 10.0;
const SHORTEST_SPAN_SECONDS: f32 = 1.0 / 60.0;

#[derive(Default)]
pub struct Fling {
    held_since: Option<Instant>,
    samples: VecDeque<(Instant, f32)>,
    /// Pixels per second, in the same direction as the list offset.
    velocity: f32,
    last_tick: Option<Instant>,
}

impl Fling {
    /// Feeds one trackpad event: `delta` is how far it moved the list offset.
    pub fn touch(&mut self, phase: TouchPhase, delta: f32, now: Instant) {
        match (phase, self.held_since) {
            (TouchPhase::Started, _) => {
                *self = Self {
                    held_since: Some(now),
                    ..Self::default()
                };
            }
            (TouchPhase::Moved, Some(_)) => {
                if delta != 0.0 {
                    self.samples.push_back((now, delta));
                }
                while self
                    .samples
                    .front()
                    .is_some_and(|(at, _)| (now - *at).as_secs_f32() > HORIZON_SECONDS)
                {
                    self.samples.pop_front();
                }
            }
            (TouchPhase::Ended, Some(held_since)) => {
                let released = self.release_velocity(held_since, now);
                *self = Self {
                    velocity: released,
                    last_tick: (released != 0.0).then_some(now),
                    ..Self::default()
                };
            }
            (TouchPhase::Cancelled, _) => self.cancel(),
            (TouchPhase::Moved, None) if delta != 0.0 => self.cancel(),
            _ => {}
        }
    }

    fn release_velocity(&self, held_since: Instant, now: Instant) -> f32 {
        let Some(&(last_moved, _)) = self.samples.back() else {
            return 0.0;
        };
        if (now - last_moved).as_secs_f32() > STOPPED_SECONDS {
            return 0.0;
        }
        let span = (now - held_since)
            .as_secs_f32()
            .clamp(SHORTEST_SPAN_SECONDS, HORIZON_SECONDS);
        let travelled: f32 = self.samples.iter().map(|(_, delta)| delta).sum();
        let velocity = travelled / span;
        if velocity.abs() < MIN_FLING_PX_PER_S {
            return 0.0;
        }
        velocity.clamp(-MAX_FLING_PX_PER_S, MAX_FLING_PX_PER_S)
    }

    /// How far to move the list this frame, or `None` when not gliding.
    pub fn tick(&mut self, now: Instant) -> Option<f32> {
        let last = self.last_tick?;
        let elapsed = (now - last).as_secs_f32();
        self.last_tick = Some(now);
        let decay_per_second = -DECELERATION_PER_MS.ln() * 1000.0;
        let kept = (-decay_per_second * elapsed).exp();
        let distance = self.velocity * (1.0 - kept) / decay_per_second;
        self.velocity *= kept;
        if self.velocity.abs() < AT_REST_PX_PER_S {
            self.cancel();
        }
        Some(distance)
    }

    #[cfg(test)]
    pub fn is_gliding(&self) -> bool {
        self.last_tick.is_some()
    }

    pub fn cancel(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const FRAME: Duration = Duration::from_micros(16_667);

    fn flick(fling: &mut Fling, start: Instant, per_frame: f32, frames: u32) -> Instant {
        fling.touch(TouchPhase::Started, 0.0, start);
        let mut now = start;
        for _ in 0..frames {
            now += FRAME;
            fling.touch(TouchPhase::Moved, per_frame, now);
        }
        now += Duration::from_millis(1);
        fling.touch(TouchPhase::Ended, 0.0, now);
        now
    }

    fn glide(fling: &mut Fling, mut now: Instant) -> (f32, Duration) {
        let released = now;
        let mut travelled = 0.0;
        while let Some(step) = fling.tick(now + FRAME) {
            now += FRAME;
            travelled += step;
            assert!(
                now - released < Duration::from_secs(10),
                "glide never settled"
            );
        }
        (travelled, now - released)
    }

    #[test]
    fn a_flick_keeps_moving_the_same_way_and_settles() {
        let mut fling = Fling::default();
        let released = flick(&mut fling, Instant::now(), -15.0, 10);
        assert!(fling.is_gliding());
        let (travelled, lasted) = glide(&mut fling, released);
        let release_speed = 15.0 * 60.0;
        let expected = release_speed / (-DECELERATION_PER_MS.ln() * 1000.0);
        assert!(travelled < 0.0);
        assert!(
            (travelled.abs() - expected).abs() < expected * 0.15,
            "{travelled} vs {expected}"
        );
        assert!(
            lasted > Duration::from_millis(1500) && lasted < Duration::from_secs(4),
            "{lasted:?}"
        );
    }

    #[test]
    fn fingers_that_stopped_before_lifting_do_not_fling() {
        let mut fling = Fling::default();
        let start = Instant::now();
        fling.touch(TouchPhase::Started, 0.0, start);
        fling.touch(TouchPhase::Moved, -30.0, start + FRAME);
        fling.touch(
            TouchPhase::Ended,
            0.0,
            start + FRAME + Duration::from_millis(60),
        );
        assert!(!fling.is_gliding());
    }

    #[test]
    fn a_slow_drag_does_not_fling() {
        let mut fling = Fling::default();
        flick(&mut fling, Instant::now(), -0.5, 10);
        assert!(!fling.is_gliding());
    }

    #[test]
    fn touching_the_trackpad_again_stops_the_glide() {
        let mut fling = Fling::default();
        let released = flick(&mut fling, Instant::now(), 20.0, 6);
        assert!(fling.tick(released + FRAME).is_some());
        fling.touch(TouchPhase::Started, 0.0, released + FRAME * 2);
        assert!(fling.tick(released + FRAME * 3).is_none());
    }

    #[test]
    fn real_system_momentum_takes_over() {
        let mut fling = Fling::default();
        let released = flick(&mut fling, Instant::now(), 20.0, 6);
        fling.touch(TouchPhase::Moved, 0.0, released);
        assert!(
            fling.is_gliding(),
            "an empty momentum event is not momentum"
        );
        fling.touch(TouchPhase::Moved, 18.0, released + FRAME);
        assert!(!fling.is_gliding());
    }

    /// A real Magic Trackpad flick recorded from this window: (milliseconds
    /// since the previous event, phase, pixels). macOS sends the finger's
    /// travel, then an empty momentum event and the end, and nothing more.
    const RECORDED_FLICK: &[(f32, TouchPhase, f32)] = &[
        (0.0, TouchPhase::Started, 0.0),
        (83.5, TouchPhase::Moved, -7.0),
        (0.2, TouchPhase::Moved, -28.0),
        (0.1, TouchPhase::Moved, -43.0),
        (0.1, TouchPhase::Moved, -20.0),
        (0.1, TouchPhase::Moved, -24.0),
        (0.0, TouchPhase::Moved, -33.0),
        (16.2, TouchPhase::Moved, -24.0),
        (0.2, TouchPhase::Moved, -22.0),
        (16.5, TouchPhase::Moved, -18.0),
        (0.1, TouchPhase::Moved, -21.0),
        (16.7, TouchPhase::Moved, -20.0),
        (0.2, TouchPhase::Moved, -19.0),
        (16.5, TouchPhase::Moved, -18.0),
        (0.2, TouchPhase::Moved, -18.0),
        (16.5, TouchPhase::Moved, -21.0),
        (0.2, TouchPhase::Moved, -18.0),
        (16.5, TouchPhase::Moved, -12.0),
        (0.1, TouchPhase::Moved, -10.0),
        (16.5, TouchPhase::Moved, -9.0),
        (0.1, TouchPhase::Moved, -15.0),
        (16.6, TouchPhase::Moved, -15.0),
        (16.6, TouchPhase::Ended, 0.0),
        (0.1, TouchPhase::Moved, 0.0),
        (0.0, TouchPhase::Ended, 0.0),
    ];

    #[test]
    fn a_recorded_trackpad_flick_glides_on() {
        let mut fling = Fling::default();
        let mut now = Instant::now();
        for &(gap_ms, phase, delta) in RECORDED_FLICK {
            now += Duration::from_secs_f32(gap_ms / 1000.0);
            fling.touch(phase, delta, now);
        }
        let (travelled, lasted) = glide(&mut fling, now);
        assert!(travelled < -300.0, "glided {travelled}px");
        assert!(lasted > Duration::from_secs(1), "glided for {lasted:?}");
    }

    #[test]
    fn release_speed_is_capped() {
        let mut fling = Fling::default();
        let released = flick(&mut fling, Instant::now(), -2000.0, 4);
        fling.tick(released + Duration::from_micros(1));
        assert!(fling.velocity.abs() <= MAX_FLING_PX_PER_S);
    }
}
