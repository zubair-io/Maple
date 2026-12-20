//! How a drag on Preview's photo at fit is split between turning the page and
//! pulling down to dismiss (#6777), as Photos does: a sideways swipe turns the
//! page, a downward pull goes back to the grid. These are the rules of Apple's
//! `PreviewCanvasPaging.swift` and the pull-down of `PreviewView+VM.swift`,
//! kept here so every host reads the same numbers.

use super::geometry::Size;

/// Travel before a touch is read as a pull or a page swipe: long enough to read
/// a direction from a real finger, whose first points wobble sideways; short
/// enough that paging never feels delayed.
pub const PREVIEW_DECISION_DISTANCE: f64 = 14.0;

/// A tap's jitter is not a flick, however fast.
const MINIMUM_FLICK_TRAVEL: f64 = 8.0;

/// Seconds of a release's velocity a flick is carried for when deciding where it
/// would land: a scroll view's normal deceleration, 0.998 per millisecond, comes to
/// rest after `0.998 / 0.002` ms of its starting speed.
const FLICK_PROJECTION: f64 = 0.499;

/// Downward travel past which a released pull dismisses.
const PULL_COMMIT_TRAVEL: f64 = 120.0;
/// Downward speed, in points per second, past which a released pull dismisses.
const PULL_COMMIT_SPEED: f64 = 700.0;
/// Travel over which the photo shrinks to `PULL_MIN_SCALE`.
const PULL_DISTANCE: f64 = 320.0;
/// Smallest the photo gets while pulled.
const PULL_MIN_SCALE: f64 = 0.6;
/// Travel over which the chrome fades away, so the photo is alone well before a commit.
const PULL_CHROME_FADE_DISTANCE: f64 = 80.0;
/// How stiff a drag past the last photo feels: the fraction of the finger's travel the
/// page follows at first, falling as it stretches.
const RUBBER_BAND: f64 = 0.55;

/// What one drag on the photo does, decided once and kept until it ends, so a pull
/// never turns into a page swipe halfway through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewDragRoute {
    #[default]
    Undecided,
    Pull,
    Page,
}

impl PreviewDragRoute {
    /// The route once `translation` (the drag's travel from its start) is known.
    /// `pull_allowed` is false while the photo pans, when a vertical drag is the pan.
    #[must_use]
    pub fn classify(self, translation: Size, pull_allowed: bool) -> Self {
        if self != Self::Undecided {
            return self;
        }
        if !pull_allowed {
            return Self::Page;
        }
        if translation.width.hypot(translation.height) < PREVIEW_DECISION_DISTANCE {
            return self;
        }
        if begins_pull(translation) {
            Self::Pull
        } else {
            Self::Page
        }
    }
}

/// A pull only has to be downward and at least as vertical as it is horizontal
/// (Photos' rule; anything stricter drops real pulls).
#[must_use]
pub fn begins_pull(translation: Size) -> bool {
    translation.height > 0.0 && translation.height >= translation.width.abs()
}

/// Where a released page swipe goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewPageTurn {
    Previous,
    Stay,
    Next,
}

impl PreviewPageTurn {
    /// Past half the page, or flicked past it, turns; anything less springs back. A
    /// drag to the left (a negative offset) shows the next photo. `velocity` is the
    /// release's horizontal speed in points per second.
    #[must_use]
    pub fn decide(offset: f64, velocity: f64, page_width: f64, can_turn: bool) -> Self {
        if !can_turn || page_width <= 0.0 || !offset.is_finite() || !velocity.is_finite() {
            return Self::Stay;
        }
        let threshold = page_width / 2.0;
        let predicted = projected(offset, velocity);
        let flicked = offset.abs() >= MINIMUM_FLICK_TRAVEL
            && predicted.abs() >= threshold
            && (predicted < 0.0) == (offset < 0.0);
        if offset.abs() < threshold && !flicked {
            Self::Stay
        } else if offset < 0.0 {
            Self::Next
        } else {
            Self::Previous
        }
    }
}

/// Where a release at `offset` moving at `velocity` points per second would come to rest.
#[must_use]
pub fn projected(offset: f64, velocity: f64) -> f64 {
    offset + velocity * FLICK_PROJECTION
}

/// A released pull dismisses past 120 points, or when flicked down.
#[must_use]
pub fn should_commit_pull(translation_y: f64, velocity_y: f64) -> bool {
    translation_y > PULL_COMMIT_TRAVEL || (translation_y > 0.0 && velocity_y > PULL_COMMIT_SPEED)
}

/// The photo's scale for a downward travel: 1 at rest, `PULL_MIN_SCALE` at full travel.
#[must_use]
pub fn pull_scale(translation_y: f64) -> f64 {
    1.0 - unit(translation_y / PULL_DISTANCE) * (1.0 - PULL_MIN_SCALE)
}

/// The chrome's opacity for a downward travel.
#[must_use]
pub fn pull_chrome_opacity(translation_y: f64) -> f64 {
    1.0 - unit(translation_y / PULL_CHROME_FADE_DISTANCE)
}

/// How far the page follows a drag of `travel` past an end it cannot turn from: all
/// of a small drag at `RUBBER_BAND` of the finger's speed, approaching `dimension`
/// ever more slowly, with the sign of the drag.
#[must_use]
pub fn rubber_band(travel: f64, dimension: f64) -> f64 {
    if dimension <= 0.0 || !travel.is_finite() {
        return 0.0;
    }
    let stretched = (1.0 - 1.0 / (travel.abs() * RUBBER_BAND / dimension + 1.0)) * dimension;
    stretched.copysign(travel)
}

fn unit(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
#[path = "preview_paging_tests.rs"]
mod tests;
