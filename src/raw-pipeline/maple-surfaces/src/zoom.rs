//! The maths of pinch to zoom, with no drawing and no state in it. It was
//! settled first in a JavaScript prototype (#6876).
//!
//! - A *level* is one resting layout. Level 0 shows whole photos, one to a
//!   row; the levels after it are square tiles, with more columns each time.
//! - The *size* of the pinched photo is the square root of its area. The
//!   fingers change only this, on a logarithmic scale.
//! - A *place* is where a size falls between levels: 1.4 is 40% of the way
//!   from level 1 to level 2.
//! - A *strip* is a row that never ends. Past a row's last photo comes the
//!   next photo of the folder, so mid-pinch the screen's edges have no holes.

use crate::layout::Spacing;

/// The most levels a grid has.
pub const MAX_LEVELS: usize = 8;
const WIDE: f32 = 600.0;
const FULL_RADIUS_TILE: f32 = 120.0;

/// How the zoom feels. Every value a designer would tune is here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feel {
    /// How far towards the next level a pinch goes before it changes to it.
    pub commit: f32,
    /// Seconds the photo takes to settle once the fingers let go.
    pub settle: f32,
    /// How much it overshoots while it settles, 0 to 1.
    pub bounce: f32,
    /// Seconds the other rows take to fade to a new layout.
    pub fade: f32,
    /// How far, in natural logs, a pinch gives past the first and last level.
    pub give: f32,
    /// Seconds of the fingers' last speed that a quick pinch carries on for.
    pub throw: f32,
}

impl Feel {
    pub const DEFAULT: Self = Self {
        commit: 0.4,
        settle: 0.42,
        bounce: 0.12,
        fade: 0.22,
        give: 0.3,
        throw: 0.12,
    };
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[must_use]
pub fn mix(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

#[must_use]
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The resting levels for a host's own places, which are about as tall as
/// `base_columns` squares across are wide.
#[must_use]
pub fn placed_levels(width: f32, base: Spacing, base_columns: u32, most: u32) -> Vec<Spacing> {
    let base = Spacing {
        columns: Some(base_columns),
        ..base
    };
    let all = levels(width, base, base_columns, most);
    let own = all.iter().rposition(|level| *level == base).unwrap_or(1);
    std::iter::once(all[0])
        .chain(all[own..].iter().copied())
        .collect()
}

/// The resting levels for a host's own `base` spacing, which lays out
/// `base_columns`. Level 0's spacing is that of whole photos. `most` is the
/// largest column count the atlas can fill a screen with.
#[must_use]
pub fn levels(width: f32, base: Spacing, base_columns: u32, most: u32) -> Vec<Spacing> {
    let square = |columns: u32| {
        let tile = width / columns as f32;
        let gap = if width >= WIDE {
            (tile / 45.0).round().clamp(1.0, 4.0)
        } else if tile > 60.0 {
            2.0
        } else {
            1.0
        };
        Spacing {
            columns: Some(columns),
            gap: gap.min(base.gap),
            padding: base.padding,
            radius: base.radius * (tile / FULL_RADIUS_TILE).min(1.0),
        }
    };
    let opened = [3, 6]
        .into_iter()
        .filter(|columns| columns * 5 <= base_columns * 3)
        .map(square);
    let denser = [5.0 / 3.0, 3.0, 5.0]
        .into_iter()
        .map(|factor| ((base_columns as f32 * factor).round() as u32).min(most))
        .scan(base_columns, |last, columns| {
            let is_a_step = columns as f32 >= *last as f32 * 1.3;
            *last = if is_a_step { columns } else { *last };
            Some(is_a_step.then_some(columns))
        })
        .flatten()
        .map(square);
    let whole = Spacing {
        columns: Some(1),
        radius: 0.0,
        ..base
    };
    std::iter::once(whole)
        .chain(opened)
        .chain(std::iter::once(base))
        .chain(denser)
        .take(MAX_LEVELS)
        .collect()
}

/// One resting level as the pinch sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rest {
    pub columns: u32,
    /// Side of a square tile; the screen's width at level 0.
    pub tile: f32,
    pub gap: f32,
    pub radius: f32,
}

/// The pinched photo's sizes at every level.
#[derive(Debug, Clone, Copy)]
pub struct Sizes<'a> {
    pub rests: &'a [Rest],
    pub aspect: f32,
    /// The photo's own place at level 1, where the host placed it.
    pub own: Option<(f32, f32)>,
}

impl Sizes<'_> {
    fn last(&self) -> usize {
        self.rests.len() - 1
    }

    /// The size the photo rests at.
    #[must_use]
    pub fn at(&self, level: usize) -> f32 {
        match (level, self.own) {
            (0, _) => self.rests[0].tile / self.aspect.sqrt(),
            (1, Some((width, height))) => (width * height).sqrt(),
            _ => self.rests[level].tile,
        }
    }

    fn aspect_at(&self, level: usize) -> f32 {
        match (level, self.own) {
            (0, _) => self.aspect,
            (1, Some((width, height))) => width / height,
            _ => 1.0,
        }
    }

    /// Where a level sits on the pinch's scale. A very wide panorama is hardly
    /// bigger whole than as a tile, and a small one in its own place hardly
    /// bigger than a square, so both levels keep some way to go.
    fn log(&self, level: usize) -> f32 {
        const LEAST_STEP: f32 = 0.4;
        let size = self.at(level).ln();
        match (level, self.own) {
            (0, _) => size.max(self.log(1) + LEAST_STEP),
            (1, Some(_)) if self.last() > 1 => size.max(self.log(2) + LEAST_STEP / 2.0),
            _ => size,
        }
    }

    /// Where a pinch that starts at `place` begins on the scale.
    #[must_use]
    pub fn log_at(&self, place: f32) -> f32 {
        let last = self.last();
        let level = (place.max(0.0) as usize).min(last - 1);
        if place < 0.0 {
            self.log(0) - place
        } else if place > last as f32 {
            self.log(last) - (place - last as f32)
        } else {
            mix(self.log(level), self.log(level + 1), place - level as f32)
        }
    }

    #[must_use]
    pub fn place(&self, log: f32) -> f32 {
        let last = self.last();
        if log >= self.log(0) {
            return self.log(0) - log;
        }
        let level = (0..last).find(|level| log > self.log(level + 1));
        match level {
            Some(level) => {
                level as f32 + (self.log(level) - log) / (self.log(level) - self.log(level + 1))
            }
            None => last as f32 + self.log(last) - log,
        }
    }

    /// Past the first and last level a pinch still gives, but less and less.
    #[must_use]
    pub fn resisted(&self, log: f32, give: f32) -> f32 {
        let soft = |over: f32| give * (1.0 - 1.0 / (over / give + 1.0));
        let (top, low) = (self.log(0), self.log(self.last()));
        if log > top {
            top + soft(log - top)
        } else if log < low {
            low - soft(low - log)
        } else {
            log
        }
    }

    /// The level a pinch lands on, given where it began and the level shown
    /// now. It changes once `commit` of the way there.
    #[must_use]
    pub fn landing(&self, place: f32, from: f32, shown: usize, commit: f32) -> usize {
        const HARDLY: f32 = 0.04;
        let moved = place - from;
        if moved.abs() < HARDLY {
            // Back where it began, or never moved.
            let is_at_rest = (from - from.round()).abs() < HARDLY;
            return if is_at_rest {
                from.round().clamp(0.0, self.last() as f32) as usize
            } else {
                shown
            };
        }
        let level = if moved > 0.0 {
            (place + 1.0 - commit).floor()
        } else {
            (place - 1.0 + commit).ceil()
        };
        level.clamp(0.0, self.last() as f32) as usize
    }

    /// The pinched photo's width and height: a square tile that opens to its
    /// whole shape on the way to the levels that show it so.
    #[must_use]
    pub fn shape(&self, place: f32) -> (f32, f32) {
        let last = self.last() as f32;
        let inside = place.clamp(0.0, last);
        let level = (inside as usize).min(self.last() - 1);
        let on = inside - level as f32;
        let between = |value: &dyn Fn(usize) -> f32, on: f32| {
            mix(value(level).ln(), value(level + 1).ln(), on).exp()
        };
        let size = between(&|level| self.at(level), on) * (inside - place).exp();
        let stretch = between(&|level| self.aspect_at(level), smooth(on)).sqrt();
        (size * stretch, size / stretch)
    }

    fn between(&self, place: f32, value: impl Fn(&Rest) -> f32) -> f32 {
        let place = place.clamp(0.0, self.last() as f32);
        let level = (place as usize).min(self.last() - 1);
        mix(
            value(&self.rests[level]),
            value(&self.rests[level + 1]),
            place - level as f32,
        )
    }

    #[must_use]
    pub fn gap(&self, place: f32) -> f32 {
        self.between(place, |rest| rest.gap)
    }

    #[must_use]
    pub fn radius(&self, place: f32) -> f32 {
        self.between(place, |rest| rest.radius)
    }
}

/// The pinched photo as it is now, which every other row is placed around.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub photo: u32,
    pub rect: Rect,
    /// Square root of its area, and the side of the square tiles beside it.
    pub tile: f32,
    pub gap: f32,
}

/// The rows of a square level around the pinched photo. Row 0 is its own.
#[derive(Debug, Clone, Copy)]
pub struct SquareStrips {
    pub anchor: Anchor,
    pub columns: u32,
}

impl SquareStrips {
    fn pitch(&self) -> f32 {
        self.anchor.tile + self.anchor.gap
    }

    #[must_use]
    pub fn top(&self, row: i64) -> f32 {
        let Anchor {
            rect, tile, gap, ..
        } = self.anchor;
        match row {
            0 => rect.y + (rect.height - tile) / 2.0,
            1.. => rect.y + rect.height + gap + (row - 1) as f32 * self.pitch(),
            _ => rect.y + row as f32 * self.pitch(),
        }
    }

    /// Left edge of the tile `across` places right of the pinched photo's
    /// column.
    #[must_use]
    pub fn left(&self, row: i64, across: i64) -> f32 {
        let Anchor {
            rect, tile, gap, ..
        } = self.anchor;
        match (row, across) {
            (0, 1..) => rect.x + rect.width + gap + (across - 1) as f32 * self.pitch(),
            (0, _) => rect.x + across as f32 * self.pitch(),
            _ => rect.x + (rect.width - tile) / 2.0 + across as f32 * self.pitch(),
        }
    }

    /// The photo at a place, which may be before the first or past the last.
    #[must_use]
    pub fn photo(&self, row: i64, across: i64) -> i64 {
        i64::from(self.anchor.photo) + row * i64::from(self.columns) + across
    }

    /// The first place, counted from the pinched photo's, that reaches past
    /// the screen's left edge.
    #[must_use]
    pub fn first_across(&self, row: i64) -> i64 {
        ((-self.left(row, 0) - self.pitch()) / self.pitch()).ceil() as i64
    }
}

/// A spring as SwiftUI and UIKit describe one: how long it takes and how much
/// it overshoots. It rests at 0.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spring {
    pub offset: f32,
    pub speed: f32,
}

impl Spring {
    #[must_use]
    pub fn after(self, seconds: f32, settle: f32, bounce: f32) -> Self {
        const STEPS_PER_SECOND: f32 = 480.0;
        let pull = std::f32::consts::TAU / settle;
        let damping = 1.0 - bounce;
        let steps = (seconds * STEPS_PER_SECOND).ceil().max(1.0);
        let step = seconds / steps;
        (0..steps as u32).fold(self, |spring, _| {
            let push = -pull * pull * spring.offset - 2.0 * damping * pull * spring.speed;
            let speed = spring.speed + push * step;
            Self {
                offset: spring.offset + speed * step,
                speed,
            }
        })
    }
}

#[cfg(test)]
#[path = "zoom_tests.rs"]
mod tests;
