//! The grid's zoom levels: which one it rests at, where the pinched photo is
//! now, and what to load meanwhile. `grid_pinch.rs` moves it and
//! `zoom_scene.rs` draws it.

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use super::GridModel;
use super::SPARE_SLOTS;
use crate::atlas::AtlasShape;
use crate::layout::Layout;
use crate::layout::Spacing;
use crate::layout::TYPICAL_ASPECT;
use crate::zoom::levels;
use crate::zoom::placed_levels;
use crate::zoom::smooth;
use crate::zoom::Feel;
use crate::zoom::Rect;
use crate::zoom::Rest;
use crate::zoom::Sizes;
use crate::zoom::Spring;
use crate::zoom::MAX_LEVELS;

/// From this place on, a pinch may be opening the photo to its whole shape.
const OPENING: f32 = 0.97;

/// The level the reader chose, kept through a resize.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Wish {
    /// The host's own spacing.
    Base,
    Whole,
    /// Square tiles, about as many or as large as [`GridModel::squares`] says.
    Squares(f32),
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Sample {
    pub(super) time: f64,
    pub(super) log: f32,
    pub(super) x: f32,
    pub(super) y: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Release {
    pub(super) size: Spring,
    pub(super) x: Spring,
    pub(super) y: Spring,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Motion {
    Rest,
    /// Fingers down at a point of the viewport.
    Pinch {
        x: f32,
        y: f32,
        log: f32,
        start: f32,
        from: f32,
    },
    /// Fingers up: how far the photo still is from where it rests.
    Settle(Release),
}

#[derive(Debug)]
pub(super) struct Zoom {
    pub(super) spacings: Vec<Spacing>,
    pub(super) rests: Vec<Rest>,
    /// The level the grid rests at, or settles to.
    pub(super) level: usize,
    pub(super) wish: Wish,
    /// The columns the last pinch landed in and the places it left empty, for
    /// when a turned device comes back to as many columns.
    pub(super) landed: (u32, u32),
    /// The level shown around the photo while it is pinched.
    pub(super) shown: usize,
    /// How far each level has faded in.
    pub(super) fades: [f32; MAX_LEVELS],
    /// The pinched photo, counted without the folders.
    pub(super) photo: u32,
    /// The point of the photo under the fingers, from 0 to 1 across and down.
    pub(super) hold: (f32, f32),
    pub(super) motion: Motion,
    pub(super) trail: VecDeque<Sample>,
    /// What was last asked for during this pinch.
    pub(super) around: (Range<u32>, bool),
    /// The level of the host's own spacing.
    pub(super) base: usize,
    pub(super) feel: Feel,
    pub(super) is_calm: bool,
}

impl Zoom {
    pub(super) fn new() -> Self {
        Self {
            spacings: Vec::new(),
            rests: Vec::new(),
            level: 0,
            wish: Wish::Base,
            landed: (0, 0),
            shown: 0,
            fades: [0.0; MAX_LEVELS],
            photo: 0,
            hold: (0.5, 0.5),
            motion: Motion::Rest,
            trail: VecDeque::with_capacity(32),
            around: (0..0, false),
            base: 0,
            feel: Feel::DEFAULT,
            is_calm: false,
        }
    }

    pub(super) fn is_active(&self) -> bool {
        let is_fading = || {
            self.fades
                .iter()
                .enumerate()
                .any(|(level, fade)| *fade != goal(level, self.shown))
        };
        !matches!(self.motion, Motion::Rest) || is_fading()
    }

    pub(super) fn is_pinching(&self) -> bool {
        matches!(self.motion, Motion::Pinch { .. })
    }

    /// The reader's choices, for a grid that starts over.
    pub(super) fn restarted(&self) -> Self {
        Self {
            wish: self.wish,
            is_calm: self.is_calm,
            ..Self::new()
        }
    }

    /// Ends any motion where it was heading.
    pub(super) fn stop(&mut self) {
        self.motion = Motion::Rest;
        self.shown = self.level;
        self.fades = std::array::from_fn(|level| goal(level, self.level));
    }

    /// How much of the picture each level is, before the shares are summed.
    pub(super) fn weight(&self, level: usize) -> f32 {
        smooth(self.fades[level])
    }
}

fn goal(level: usize, shown: usize) -> f32 {
    f32::from(u8::from(level == shown))
}

/// Whether an atlas cell has too few pixels for a photo whose longer side
/// covers this many.
fn is_large(shape: AtlasShape, pixels: f32) -> bool {
    const TOO_LARGE: f32 = 1.75;
    pixels > shape.cell as f32 * TOO_LARGE
}

/// The pinched photo's centre of zoom now, in viewport points.
#[derive(Debug, Clone, Copy)]
pub(super) struct Lead {
    pub(super) place: f32,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) hold: (f32, f32),
}

impl GridModel {
    /// Lays the photos out for the viewport and spacing at the level the
    /// reader chose. Ends a pinch.
    pub(super) fn relevel(&mut self, width: f32, height: f32) {
        let places = self
            .places
            .take()
            .filter(|places| places.count() == self.count);
        if let Some(places) = &places {
            let columns = ((width / places.typical()).round() as u32).max(1);
            let most = self.most_columns(width, height, columns * 5);
            self.zoom.spacings = placed_levels(width, self.spacing, columns, most);
            self.zoom.base = 1;
        } else {
            let base = self.square_layout(width, height, self.spacing);
            let most = self.most_columns(width, height, base.columns * 5);
            let own = Spacing {
                columns: self.spacing.columns.map(|_| base.columns),
                ..self.spacing
            };
            self.zoom.spacings = levels(width, own, base.columns, most);
            self.zoom.base = self
                .zoom
                .spacings
                .iter()
                .rposition(|spacing| *spacing == own)
                .unwrap_or(1);
        }
        self.places = places;
        self.zoom.rests = self
            .zoom
            .spacings
            .iter()
            .enumerate()
            .map(|(level, spacing)| {
                let own = self.places.as_ref().filter(|_| level == 1);
                let layout = Layout::with_spacing(width, height, *spacing);
                Rest {
                    columns: if level == 0 { 1 } else { layout.columns },
                    tile: match own {
                        _ if level == 0 => width,
                        Some(places) => places.typical(),
                        None => layout.tile,
                    },
                    gap: spacing.gap,
                    radius: spacing.radius,
                }
            })
            .collect();
        let nearest = |squares: f32| {
            let away = |level: &usize| (self.squares(*level) / squares).ln().abs();
            (1..self.zoom.rests.len()).min_by(|a, b| away(a).total_cmp(&away(b)))
        };
        let level = match self.zoom.wish {
            Wish::Whole => 0,
            Wish::Squares(squares) => nearest(squares).unwrap_or(1),
            Wish::Base => self.zoom.base,
        };
        self.zoom.level = level;
        self.zoom.stop();
        let layout = self.level_layout(width, height, level);
        let (columns, skip) = self.zoom.landed;
        let is_as_landed = layout.columns == columns && !layout.is_placed();
        self.layout = layout.with_skip(if is_as_landed { skip } else { 0 });
    }

    fn square_layout(&self, width: f32, height: f32, spacing: Spacing) -> Layout {
        let most = spacing
            .columns
            .map(|columns| self.most_columns(width, height, columns));
        Layout::with_spacing(
            width,
            height,
            Spacing {
                columns: most.or(spacing.columns),
                ..spacing
            },
        )
        .with_folders(self.folders)
        .with_bottom_inset(self.bottom_inset)
        .with_head(self.head)
    }

    /// The largest column count the atlas can fill a screen with, or `least`
    /// columns capped to it.
    fn most_columns(&self, width: f32, height: f32, least: u32) -> u32 {
        let pinnable = self.shape.capacity().saturating_sub(SPARE_SLOTS);
        let fits = |columns: u32| {
            let spacing = Spacing {
                columns: Some(columns),
                ..self.spacing
            };
            Layout::with_spacing(width, height, spacing).max_visible_with_folders() <= pinnable
        };
        match least {
            0 | 1 => 1,
            _ if fits(least) => least,
            _ => (1..least).rev().find(|columns| fits(*columns)).unwrap_or(1),
        }
    }

    pub(super) fn level_layout(&self, width: f32, height: f32, level: usize) -> Layout {
        let spacing = self.zoom.spacings[level];
        if level == 0 {
            let aspects: Vec<f32> = (0..self.photos()).map(|photo| self.aspect(photo)).collect();
            Layout::whole(width, height, spacing, &aspects)
                .with_folders(self.folders)
                .with_bottom_inset(self.bottom_inset)
                .with_head(self.head)
        } else if let Some(places) = self.places.as_ref().filter(|_| level == 1) {
            Layout::placed(width, height, spacing, Arc::clone(places))
                .with_bottom_inset(self.bottom_inset)
                .with_head(self.head)
        } else {
            self.square_layout(width, height, spacing)
        }
    }

    pub(super) fn photos(&self) -> u32 {
        self.count - self.folders
    }

    pub(super) fn aspect(&self, photo: u32) -> f32 {
        self.aspects
            .get(photo as usize)
            .copied()
            .filter(|aspect| *aspect > 0.0)
            .or_else(|| self.own_size(photo).map(|(width, height)| width / height))
            .unwrap_or(TYPICAL_ASPECT)
    }

    /// The size the host gave a photo.
    fn own_size(&self, photo: u32) -> Option<(f32, f32)> {
        let rect = self.places.as_ref()?.rect(photo)?;
        Some((rect.width, rect.height))
    }

    /// The width over the height of a photo, as soon as the host knows it.
    /// The photos on screen stay where they are; the host is told through
    /// [`Self::take_moved`] when that takes a new scroll offset.
    pub fn set_aspect(&mut self, id: u32, aspect: f32) {
        let Some(photo) = id.checked_sub(self.folders) else {
            return;
        };
        if id >= self.count || !aspect.is_finite() || aspect <= 0.0 {
            return;
        }
        let aspect = aspect.clamp(0.05, 20.0);
        if self.aspects.len() < self.photos() as usize {
            self.aspects.resize(self.photos() as usize, 0.0);
        }
        let before = std::mem::replace(&mut self.aspects[photo as usize], aspect);
        if !self.layout.is_whole() || before == aspect {
            return;
        }
        let first = self
            .layout
            .nearest_photo(0.0, self.scroll, self.count)
            .unwrap_or(0);
        let shift = self.layout.set_aspect(photo, aspect);
        if photo < first && self.scroll > 0.0 {
            self.scroll += shift;
        }
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.moved = true;
        self.dirty = true;
        self.shown_rows = 0..0;
        self.refresh();
    }

    /// True once after the grid changed its own scroll offset or height; the
    /// host then takes both over into its scroller.
    pub fn take_moved(&mut self) -> bool {
        std::mem::take(&mut self.moved)
    }

    /// Keeps the settling from overshooting, for a reader who asked their
    /// device for less motion.
    pub fn set_calm(&mut self, is_calm: bool) {
        self.zoom.is_calm = is_calm;
    }

    /// Goes to the level the reader left the grid at: what [`Self::zoom`]
    /// returned then.
    pub fn set_zoom(&mut self, zoom: f32) {
        self.held = None;
        self.zoom.wish = if zoom == 0.0 {
            Wish::Whole
        } else if zoom > 0.0 {
            Wish::Squares(zoom)
        } else {
            Wish::Base
        };
        self.relevel(self.layout.width, self.layout.height);
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.shown_rows = 0..0;
        self.moved = true;
        self.dirty = true;
        self.refresh();
    }

    /// The reader's level: 0 for whole photos, a negative number for the
    /// host's own spacing, or else how large the squares are: the columns
    /// across when the host fixes those, their side in points when it doesn't.
    #[must_use]
    pub fn zoom(&self) -> f32 {
        match self.zoom.wish {
            Wish::Base => -1.0,
            Wish::Whole => 0.0,
            Wish::Squares(squares) => squares,
        }
    }

    pub(super) fn squares(&self, level: usize) -> f32 {
        let rest = self.zoom.rests[level];
        match self.spacing.columns {
            Some(_) => rest.columns as f32,
            None => rest.tile,
        }
    }

    /// Where the grid is, in points down from its first row: past either end
    /// by what the host's header or scroller adds.
    #[must_use]
    pub fn offset(&self) -> f32 {
        self.scroll + self.overscroll
    }

    /// Columns at the level shown now; 1 for whole photos.
    #[must_use]
    pub fn columns(&self) -> u32 {
        self.zoom
            .rests
            .get(self.zoom.shown)
            .map_or(1, |rest| rest.columns)
    }

    /// Whether the photos are away from where they rest. The host then calls
    /// [`Self::advance`] on every refresh.
    #[must_use]
    pub fn is_zooming(&self) -> bool {
        self.zoom.is_active()
    }

    pub(super) fn sizes(&self) -> Sizes<'_> {
        self.sizes_of(self.zoom.photo)
    }

    pub(super) fn sizes_of(&self, photo: u32) -> Sizes<'_> {
        Sizes {
            rests: &self.zoom.rests,
            aspect: self.aspect(photo),
            own: self.own_size(photo),
        }
    }

    /// Where the pinched photo rests at the grid's level, in viewport points.
    pub(super) fn rest_rect(&self) -> Rect {
        let id = self.folders + self.zoom.photo;
        let (x, y) = self.layout.origin(id, self.count);
        let (width, height) = self.layout.size(id, self.count);
        Rect {
            x,
            y: y - self.scroll - self.overscroll,
            width,
            height,
        }
    }

    pub(super) fn lead(&self) -> Lead {
        let hold = self.zoom.hold;
        let release = match self.zoom.motion {
            Motion::Pinch { x, y, log, .. } => {
                return Lead {
                    place: self.sizes().place(log),
                    x,
                    y,
                    hold,
                }
            }
            Motion::Settle(release) => release,
            Motion::Rest => Release::default(),
        };
        let rest = self.rest_rect();
        let level = self.zoom.level as f32;
        let sizes = self.sizes();
        Lead {
            place: match release.size.offset {
                0.0 => level,
                offset => sizes.place(sizes.log_at(level) + offset),
            },
            x: rest.x + hold.0 * rest.width + release.x.offset,
            y: rest.y + hold.1 * rest.height + release.y.offset,
            hold,
        }
    }

    /// While pinching, wants the photos around the pinched one: as many as
    /// the denser of the two nearest levels shows, nearest first.
    pub(super) fn refresh_pinch(&mut self) {
        let lead = self.lead();
        let last = self.zoom.rests.len() - 1;
        let densest = (lead.place.ceil().max(0.0) as usize)
            .max(self.zoom.shown)
            .clamp(1, last);
        let Rest {
            columns, tile, gap, ..
        } = self.zoom.rests[densest];
        let rows = |points: f32| (points.max(0.0) / (tile + gap)).ceil() as u32 + 1;
        let photo = self.zoom.photo;
        let pinnable = self.shape.capacity().saturating_sub(SPARE_SLOTS);
        let before = (rows(lead.y) * columns).min(pinnable / 2);
        let after = (rows(self.layout.height - lead.y) * columns).min(pinnable / 2);
        let range = photo.saturating_sub(before)..(photo + after).min(self.photos());
        let is_opening = lead.place < OPENING;
        if (range.clone(), is_opening) == self.zoom.around {
            return;
        }
        self.zoom.around = (range.clone(), is_opening);
        let folders = self.folders;
        let nearest_first = (0..before.max(after))
            .flat_map(|away| [photo.checked_sub(away), photo.checked_add(away + 1)])
            .flatten()
            .filter(|photo| range.contains(photo))
            .map(|photo| folders + photo);
        self.next_wanted.clear();
        self.next_wanted.extend(nearest_first);
        self.take_next_wanted();
        if is_opening {
            self.want_wholes(photo);
        }
    }

    /// Wants the photos on screen that are drawn much larger than an atlas
    /// cell, so that they are sharp.
    pub(super) fn want_large(&mut self) {
        let (layout, count, shape, scale) = (&self.layout, self.count, self.shape, self.scale);
        let shown = layout.items_in_rows(self.shown_rows.clone(), count);
        self.wholes.want(shown.filter(|id| {
            let (width, height) = layout.size(*id, count);
            is_large(shape, width.max(height) * scale)
        }));
    }

    pub(super) fn is_large(&self, width: f32, height: f32) -> bool {
        is_large(self.shape, width.max(height) * self.scale)
    }

    /// Wants the whole photos on screen, then their neighbours.
    pub(super) fn want_wholes(&mut self, first: u32) {
        let (folders, photos) = (self.folders, self.photos());
        let layers = self.wholes.shape().layers;
        let ids = (0..layers)
            .flat_map(|away| [first.checked_add(away), first.checked_sub(away + 1)])
            .flatten()
            .filter(|photo| *photo < photos)
            .map(|photo| folders + photo);
        self.wholes.want(ids);
    }
}
