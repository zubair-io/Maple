//! Two fingers on the grid: following them, landing on a level and settling.

use super::zooming::Motion;
use super::zooming::Release;
use super::zooming::Sample;
use super::zooming::Wish;
use super::GridModel;
use crate::layout::Layout;
use crate::zoom::mix;
use crate::zoom::smooth;
use crate::zoom::Spring;

const TRAIL_SECONDS: f64 = 0.09;
const MOST_THROWN: f32 = 0.7;

impl GridModel {
    /// Two fingers came down around a point of the viewport. Returns false
    /// when there is no photo to zoom.
    pub fn pinch_begin(&mut self, x: f32, y: f32) -> bool {
        let content_y = y + self.scroll + self.overscroll;
        let Some(nearest) = self.layout.nearest_photo(x, content_y, self.count) else {
            return false;
        };
        self.held = None;
        let is_settled = match self.zoom.motion {
            Motion::Settle(release) => {
                release.size.offset.abs() < 0.006 && release.x.offset.abs() < 2.0
            }
            Motion::Rest | Motion::Pinch { .. } => true,
        };
        if is_settled {
            self.zoom.motion = Motion::Rest;
            self.zoom.photo = nearest;
        }
        let lead = self.lead();
        self.overscroll = 0.0;
        let (width, height) = self.sizes().shape(lead.place);
        let left = lead.x - lead.hold.0 * width;
        let top = lead.y - lead.hold.1 * height;
        self.zoom.hold = ((x - left) / width, (y - top) / height);
        let log = self.sizes().log_at(lead.place);
        self.zoom.motion = Motion::Pinch {
            x,
            y,
            log,
            start: log,
            from: lead.place,
        };
        self.zoom.trail.clear();
        self.zoom.around = (0..0, false);
        self.dirty = true;
        self.refresh();
        true
    }

    /// The fingers' middle, and how far apart they are against the start.
    /// `time` is in seconds, on any clock that runs evenly.
    pub fn pinch_move(&mut self, x: f32, y: f32, scale: f32, time: f64) {
        let Motion::Pinch { start, from, .. } = self.zoom.motion else {
            return;
        };
        if !(x.is_finite() && y.is_finite() && scale.is_finite() && scale > 0.0) {
            return;
        }
        let feel = self.zoom.feel;
        let sizes = self.sizes();
        let log = sizes.resisted(start + scale.ln(), feel.give);
        let place = sizes.place(log);
        let shown = sizes.landing(place, from, self.zoom.shown, feel.commit);
        // A whole photo has only one place across the screen, so it moves
        // there as it opens instead of afterwards.
        let rest_x = self.zoom.hold.0 * self.zoom.rests[0].tile;
        let x = mix(x, rest_x, smooth(1.0 - place));
        self.zoom.shown = shown;
        self.zoom.motion = Motion::Pinch {
            x,
            y,
            log,
            start,
            from,
        };
        self.zoom.trail.push_back(Sample { time, log, x, y });
        while self.zoom.trail.len() > 2 && time - self.zoom.trail[0].time > TRAIL_SECONDS {
            self.zoom.trail.pop_front();
        }
        self.dirty = true;
        self.refresh();
    }

    /// The fingers let go, or the system took the touch away. The grid is at
    /// its new level from here on, with a new scroll offset; the photos catch
    /// up while the host goes on scrolling as usual.
    pub fn pinch_end(&mut self, time: f64) {
        let Motion::Pinch {
            x, y, log, from, ..
        } = self.zoom.motion
        else {
            return;
        };
        let speed = self.release_speed(time);
        let feel = self.zoom.feel;
        let thrown = (speed.log * feel.throw).clamp(-MOST_THROWN, MOST_THROWN);
        let sizes = self.sizes();
        let place = sizes.place(log + thrown);
        let level = sizes.landing(place, from, self.zoom.shown, feel.commit);
        self.settle_to(level, x, y, log, speed);
    }

    /// One level larger (`by` −1) or smaller (`by` 1) around the middle of the
    /// screen, for a key or a button.
    pub fn zoom_step(&mut self, by: i32) {
        let (x, y) = (self.layout.width / 2.0, self.layout.height / 2.0);
        let last = self.zoom.rests.len().saturating_sub(1) as i64;
        let level = (self.zoom.level as i64 + i64::from(by)).clamp(0, last) as usize;
        if self.zoom.is_pinching() || level == self.zoom.level || !self.pinch_begin(x, y) {
            return;
        }
        if let Motion::Pinch { log, .. } = self.zoom.motion {
            self.settle_to(level, x, y, log, Sample::default());
        }
    }

    /// Per second, over the last moments before the fingers let go.
    fn release_speed(&self, time: f64) -> Sample {
        const STALE_SECONDS: f64 = 0.06;
        let (Some(first), Some(last)) = (self.zoom.trail.front(), self.zoom.trail.back()) else {
            return Sample::default();
        };
        if self.zoom.trail.len() < 2 || time - last.time > STALE_SECONDS {
            return Sample::default();
        }
        let seconds = (last.time - first.time).max(0.008) as f32;
        Sample {
            time: 0.0,
            log: (last.log - first.log) / seconds,
            x: (last.x - first.x) / seconds,
            y: (last.y - first.y) / seconds,
        }
    }

    fn settle_to(&mut self, level: usize, x: f32, y: f32, log: f32, speed: Sample) {
        if level != self.zoom.level {
            let layout = self.level_layout(self.layout.width, self.layout.height, level);
            let skip = self.skip_under(&layout, x, y);
            self.zoom.level = level;
            self.zoom.wish = match level {
                0 => Wish::Whole,
                _ if level == self.zoom.base => Wish::Base,
                _ => Wish::Squares(self.squares(level)),
            };
            self.zoom.landed = (layout.columns, skip);
            self.layout = layout.with_skip(skip);
        }
        self.zoom.shown = level;
        (self.scroll, self.overscroll) = (0.0, 0.0);
        let rest = self.rest_rect();
        let hold = self.zoom.hold;
        let offset = (rest.y + hold.1 * rest.height - y)
            .clamp(-self.top_inset, self.layout.max_scroll(self.count));
        (self.scroll, self.overscroll) = (offset.max(0.0), offset.min(0.0));
        let sizes = self.sizes();
        self.zoom.motion = Motion::Settle(Release {
            size: Spring {
                offset: log - sizes.log_at(level as f32),
                speed: speed.log,
            },
            x: Spring {
                offset: x - (rest.x + hold.0 * rest.width),
                speed: speed.x,
            },
            y: Spring {
                offset: y - (rest.y + hold.1 * rest.height - offset),
                speed: speed.y,
            },
        });
        self.shown_rows = 0..0;
        self.moved = true;
        self.dirty = true;
        self.refresh();
    }

    /// How many places the first row leaves empty so the photo lands in the
    /// column nearest the fingers; none when that row would be on screen.
    fn skip_under(&self, layout: &Layout, x: f32, y: f32) -> u32 {
        if layout.is_whole() || layout.is_placed() {
            return 0;
        }
        let (hold, photo) = (self.zoom.hold, self.zoom.photo);
        let left = x - hold.0 * layout.tile - layout.spacing.padding;
        let column = (left / layout.pitch())
            .round()
            .clamp(0.0, (layout.columns - 1) as f32) as u32;
        let skip = (column + layout.columns - photo % layout.columns) % layout.columns;
        let skipped = layout.clone().with_skip(skip);
        let top = skipped.origin(self.folders + photo, self.count).1 + hold.1 * layout.tile;
        let first_row_end = layout.photo_top(self.count) + layout.tile;
        if top - y > first_row_end {
            skip
        } else {
            0
        }
    }

    /// Moves the settling and the fades on by `seconds`. Returns whether the
    /// grid is still zooming.
    pub fn advance(&mut self, seconds: f32) -> bool {
        if !self.is_zooming() {
            return false;
        }
        let seconds = seconds.clamp(0.0, 0.04);
        let feel = self.zoom.feel;
        if let Motion::Settle(release) = self.zoom.motion {
            let bounce = if self.zoom.is_calm { 0.0 } else { feel.bounce };
            let after = |spring: Spring| spring.after(seconds, feel.settle, bounce);
            let release = Release {
                size: after(release.size),
                x: after(release.x),
                y: after(release.y),
            };
            self.zoom.motion = if release.is_still() {
                Motion::Rest
            } else {
                Motion::Settle(release)
            };
        }
        let step = seconds / feel.fade;
        let shown = self.zoom.shown;
        self.zoom.fades = std::array::from_fn(|level| {
            let fade = self.zoom.fades[level];
            if level == shown {
                (fade + step).min(1.0)
            } else {
                (fade - step).max(0.0)
            }
        });
        self.dirty = true;
        self.is_zooming()
    }
}

impl Release {
    fn is_still(&self) -> bool {
        self.size.offset.abs() < 0.0004
            && self.size.speed.abs() < 0.01
            && self.x.offset.hypot(self.y.offset) < 0.15
            && self.x.speed.hypot(self.y.speed) < 4.0
    }
}
