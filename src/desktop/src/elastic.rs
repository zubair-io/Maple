//! Rubber-band overscroll for the grid. GPUI clamps a scroll at the list's
//! edges, so without this a trackpad swipe stops dead instead of stretching
//! past the edge and springing back the way a native Mac list does.
use std::time::Instant;

use gpui::TouchPhase;

/// AppKit's rubber-band constant: how stiffly the content resists a pull.
const RESISTANCE: f32 = 0.55;
/// Time constant of the spring back to the edge.
const SPRING_SECONDS: f32 = 0.09;
/// Momentum reaching an edge bounces out by this many frames of its travel,
/// once, the way AppKit turns a fling's speed into one bounce.
const MOMENTUM_BOUNCE_FRAMES: f32 = 3.0;
const AT_REST_PX: f32 = 0.5;
const FIRST_FRAME_SECONDS: f32 = 1.0 / 60.0;

#[derive(Default)]
pub struct Elastic {
    /// Unresisted distance past the edge: positive past the top, negative
    /// past the bottom.
    stretch: f32,
    held: bool,
    bounced: bool,
    last_tick: Option<Instant>,
}

impl Elastic {
    /// Takes the list's offset after it applied this event (unclamped, 0 at
    /// the top, `-max` at the bottom) and returns the offset to keep.
    pub fn scroll(&mut self, offset: f32, max: f32, phase: TouchPhase) -> f32 {
        if phase == TouchPhase::Started {
            self.held = true;
            self.bounced = false;
        }
        let reached = offset + self.stretch;
        let edge = reached.clamp(-max.max(0.0), 0.0);
        let excess = reached - edge;
        let growing = excess != 0.0
            && (self.stretch == 0.0
                || excess.signum() == self.stretch.signum() && excess.abs() > self.stretch.abs());
        self.stretch = match (self.held, growing) {
            (true, _) | (false, false) => excess,
            (false, true) if self.bounced => self.stretch,
            (false, true) => {
                self.bounced = true;
                self.stretch + (excess - self.stretch) * MOMENTUM_BOUNCE_FRAMES
            }
        };
        if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.held = false;
        }
        edge
    }

    /// Advances the spring back to the edge. True while it still moves, so
    /// the caller asks for another frame.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.held || self.stretch == 0.0 {
            self.last_tick = None;
            return false;
        }
        let elapsed = self
            .last_tick
            .map_or(FIRST_FRAME_SECONDS, |last| (now - last).as_secs_f32());
        self.last_tick = Some(now);
        self.stretch *= (-elapsed / SPRING_SECONDS).exp();
        if self.stretch.abs() < AT_REST_PX {
            *self = Self::default();
            return false;
        }
        true
    }

    /// How far to draw the content past the edge: the stretch with
    /// AppKit's diminishing resistance, never more than `extent`.
    pub fn displacement(&self, extent: f32) -> f32 {
        if extent <= 0.0 {
            return 0.0;
        }
        let pulled = self.stretch.abs();
        let resisted = (1.0 - 1.0 / (pulled * RESISTANCE / extent + 1.0)) * extent;
        resisted.copysign(self.stretch)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const MAX: f32 = 1000.0;

    #[test]
    fn scrolling_inside_the_content_never_stretches() {
        let mut elastic = Elastic::default();
        assert_eq!(elastic.scroll(-400.0, MAX, TouchPhase::Started), -400.0);
        assert_eq!(elastic.scroll(-420.0, MAX, TouchPhase::Moved), -420.0);
        assert_eq!(elastic.displacement(800.0), 0.0);
    }

    #[test]
    fn a_held_pull_stretches_and_pulling_back_unwinds_it_first() {
        let mut elastic = Elastic::default();
        elastic.scroll(0.0, MAX, TouchPhase::Started);
        assert_eq!(elastic.scroll(60.0, MAX, TouchPhase::Moved), 0.0);
        assert!(elastic.displacement(800.0) > 0.0);
        assert!(elastic.displacement(800.0) < 60.0);
        assert_eq!(elastic.scroll(-40.0, MAX, TouchPhase::Moved), 0.0);
        assert_eq!(elastic.scroll(-30.0, MAX, TouchPhase::Moved), -10.0);
        assert_eq!(elastic.displacement(800.0), 0.0);
    }

    #[test]
    fn the_bottom_edge_stretches_the_other_way() {
        let mut elastic = Elastic::default();
        elastic.scroll(-MAX, MAX, TouchPhase::Started);
        assert_eq!(elastic.scroll(-MAX - 50.0, MAX, TouchPhase::Moved), -MAX);
        assert!(elastic.displacement(800.0) < 0.0);
    }

    #[test]
    fn momentum_bounces_once_then_springs_back() {
        let mut elastic = Elastic::default();
        elastic.scroll(-500.0, MAX, TouchPhase::Started);
        elastic.scroll(-500.0, MAX, TouchPhase::Ended);
        assert_eq!(elastic.scroll(20.0, MAX, TouchPhase::Moved), 0.0);
        let bounce = elastic.displacement(800.0);
        assert!(bounce > elastic_displacement_for(20.0));
        elastic.scroll(15.0, MAX, TouchPhase::Moved);
        assert_eq!(elastic.displacement(800.0), bounce);

        let start = Instant::now();
        let mut frames = 0;
        while elastic.tick(start + Duration::from_millis(16 * frames)) {
            frames += 1;
            assert!(frames < 120, "spring never settled");
        }
        assert_eq!(elastic.displacement(800.0), 0.0);
    }

    #[test]
    fn holding_the_stretch_keeps_it_until_release() {
        let mut elastic = Elastic::default();
        elastic.scroll(0.0, MAX, TouchPhase::Started);
        elastic.scroll(80.0, MAX, TouchPhase::Moved);
        assert!(!elastic.tick(Instant::now()));
        elastic.scroll(0.0, MAX, TouchPhase::Ended);
        assert!(elastic.tick(Instant::now()));
    }

    #[test]
    fn displacement_never_exceeds_the_extent() {
        let mut elastic = Elastic::default();
        elastic.scroll(0.0, MAX, TouchPhase::Started);
        elastic.scroll(1.0e6, MAX, TouchPhase::Moved);
        let shown = elastic.displacement(800.0);
        assert!(shown > 790.0 && shown <= 800.0);
    }

    fn elastic_displacement_for(stretch: f32) -> f32 {
        Elastic {
            stretch,
            ..Elastic::default()
        }
        .displacement(800.0)
    }
}
