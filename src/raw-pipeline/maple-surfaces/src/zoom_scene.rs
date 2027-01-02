//! What a pinched grid looks like: the pinched photo on top, and every level
//! that is still fading placed around it.

use super::zooming::Lead;
use super::GridModel;
use super::TileInstance;
use super::KIND_GROUND;
use crate::places::Places;
use crate::zoom::smooth;
use crate::zoom::Anchor;
use crate::zoom::Rect;
use crate::zoom::SquareStrips;
use crate::zoom::MAX_LEVELS;

#[path = "scene_pictures.rs"]
mod pictures;
#[path = "scene_places.rs"]
mod placed;

use placed::PlacedScene;

const LEAST_WEIGHT: f32 = 0.002;
/// A tile with a shorter side than this, in points, has smaller marks.
const FULL_MARK_TILE: f32 = 100.0;
/// Leaves what is around a tile alone.
const NO_MARGIN: f32 = -1.0;

/// How a tile is drawn over what is there already.
#[derive(Debug, Clone, Copy)]
pub(super) struct Look {
    /// In points, as the margin is.
    radius: f32,
    alpha: f32,
    opacity: f32,
    margin: f32,
}

impl Look {
    pub(super) const PLAIN: Self = Self {
        radius: 0.0,
        alpha: 1.0,
        opacity: 1.0,
        margin: NO_MARGIN,
    };
}

struct Scene {
    anchor: Anchor,
    place: f32,
    radius: f32,
}

/// One level of a scene, with the rows it has above and below the pinched one.
struct Rows {
    strips: SquareStrips,
    /// The pinched photo's column at rest.
    column: i64,
    above: i64,
    below: i64,
}

impl GridModel {
    fn scene(&self) -> Scene {
        let Lead { place, x, y, hold } = self.lead();
        let sizes = self.sizes_of(self.zoom.photo);
        let (width, height) = sizes.shape(place);
        Scene {
            anchor: Anchor {
                photo: self.zoom.photo,
                rect: Rect {
                    x: x - hold.0 * width,
                    y: y - hold.1 * height,
                    width,
                    height,
                },
                tile: (width * height).sqrt(),
                gap: sizes.gap(place),
            },
            place,
            radius: sizes.radius(place),
        }
    }

    /// How far down the folders, and a header the host shows above the grid,
    /// are scrolled while the grid zooms: they follow the first photo row. At
    /// rest this is the scroll offset.
    #[must_use]
    pub fn visual_scroll(&self) -> f32 {
        if !self.is_zooming() {
            return self.scroll + self.overscroll;
        }
        self.scene_scroll(&self.scene())
    }

    fn scene_scroll(&self, scene: &Scene) -> f32 {
        let (tops, weights) = (0..self.zoom.rests.len())
            .map(|level| (level, self.zoom.weight(level)))
            .filter(|(_, weight)| *weight > LEAST_WEIGHT)
            .fold((0.0, 0.0), |(tops, weights), (level, weight)| {
                let top = self.first_top(level, scene);
                (tops + weight * top, weights + weight)
            });
        if weights == 0.0 {
            return self.scroll;
        }
        self.layout.photo_top(self.count) - tops / weights
    }

    /// Where the first photo row of a level is in the viewport.
    fn first_top(&self, level: usize, scene: &Scene) -> f32 {
        if level == 0 {
            let scale = self.whole_scale(scene);
            let above: f32 = (0..scene.anchor.photo)
                .map(|photo| self.whole_height(photo, scale) + scene.anchor.gap)
                .sum();
            return self.whole_top(scene, scale) - above;
        }
        if let Some(places) = self.places_at(level) {
            return PlacedScene::new(places, scene).top();
        }
        let rows = self.rows_of(level, scene);
        rows.strips.top(-rows.above)
    }

    fn places_at(&self, level: usize) -> Option<&Places> {
        self.places.as_deref().filter(|_| level == 1)
    }

    fn rows_of(&self, level: usize, scene: &Scene) -> Rows {
        let columns = self.zoom.rests[level].columns;
        let skip = if level == self.zoom.level {
            self.layout.skip
        } else {
            0
        };
        let place = scene.anchor.photo + skip;
        let last = self.photos() - 1 + skip;
        Rows {
            strips: SquareStrips {
                anchor: scene.anchor,
                columns,
            },
            column: i64::from(place % columns),
            above: i64::from(place / columns),
            below: i64::from(last / columns - place / columns),
        }
    }

    pub(super) fn fill_zoom(&self, tiles: &mut Vec<TileInstance>) {
        let scene = self.scene();
        let mut layers: [(f32, usize); MAX_LEVELS] =
            std::array::from_fn(|level| (self.zoom.weight(level), level));
        layers.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Each level covers the one before with just enough opacity for the
        // result to be an exact mix of them all.
        let shown = layers.iter().filter(|(weight, _)| *weight > LEAST_WEIGHT);
        shown.fold(0.0, |before, (weight, level)| {
            let sum = before + weight;
            let look = Look {
                radius: scene.radius,
                alpha: weight / sum,
                opacity: 1.0,
                margin: scene.anchor.gap,
            };
            if *level == 0 {
                self.push_wholes(tiles, &scene, look);
            } else if let Some(places) = self.places_at(*level) {
                self.push_placed(tiles, &scene, places, look);
            } else {
                self.push_squares(tiles, &scene, *level, look);
            }
            sum
        });
        let scroll = self.scene_scroll(&scene);
        let folder_end = self.layout.photo_top(self.count) - scroll;
        if folder_end > 0.0 {
            let rows = self.layout.visible_rows(scroll.max(0.0), self.count);
            let folders = self.layout.items_in_rows(rows, self.count);
            for id in folders.start..folders.end.min(self.folders) {
                self.push_at_rest(tiles, id, scroll);
            }
        }
        self.push_labels(tiles, scroll);
        let leading = Look {
            radius: scene.radius,
            alpha: 1.0,
            opacity: 1.0,
            margin: NO_MARGIN,
        };
        self.push_photo(tiles, scene.anchor.photo, scene.anchor.rect, leading);
    }

    fn push_squares(&self, tiles: &mut Vec<TileInstance>, scene: &Scene, level: usize, look: Look) {
        let rows = self.rows_of(level, scene);
        let rest = self.zoom.rests[level];
        let padding = self.layout.spacing.padding;
        let rest_x = padding + rows.column as f32 * (rest.tile + rest.gap);
        // At rest a row ends at its last column. Away from there the photos
        // that go on past its ends fade in.
        let away = ((scene.place - level as f32).abs() / 0.1)
            .max((scene.anchor.rect.x - rest_x).abs() / 16.0);
        let past_ends = smooth(away);
        let tile = scene.anchor.tile;
        let height = self.layout.height;
        let row = |row: i64, top: f32, tiles: &mut Vec<TileInstance>| {
            let first = rows.strips.first_across(row);
            let places = (first..).map(|across| (across, rows.strips.left(row, across)));
            for (across, x) in places.take_while(|(_, x)| *x < self.layout.width) {
                if (row, across) == (0, 0) {
                    continue;
                }
                let column = rows.column + across;
                let is_past_end = column < 0 || column >= i64::from(rows.strips.columns);
                let look = Look {
                    opacity: if is_past_end { past_ends } else { 1.0 },
                    ..look
                };
                let rect = Rect {
                    x,
                    y: top,
                    width: tile,
                    height: tile,
                };
                let photo = u32::try_from(rows.strips.photo(row, across)).ok();
                match photo.filter(|photo| *photo < self.photos()) {
                    Some(photo) => self.push_photo(tiles, photo, rect, look),
                    None => self.push_ground(tiles, rect, look),
                }
            }
        };
        for (index, top) in (0..=rows.below)
            .map(|index| (index, rows.strips.top(index)))
            .take_while(|(_, top)| *top < height)
        {
            row(index, top, tiles);
        }
        for (index, top) in (1..=rows.above)
            .map(|index| (-index, rows.strips.top(-index)))
            .take_while(|(_, top)| *top + tile > 0.0)
        {
            row(index, top, tiles);
        }
        let first = rows.strips.top(-rows.above);
        let end = rows.strips.top(rows.below) + tile;
        self.push_ground_around(tiles, first, end, look);
    }

    fn whole_scale(&self, scene: &Scene) -> f32 {
        scene.anchor.tile / self.sizes_of(scene.anchor.photo).at(0)
    }

    fn whole_height(&self, photo: u32, scale: f32) -> f32 {
        self.layout.width / self.aspect(photo) * scale
    }

    fn whole_top(&self, scene: &Scene, scale: f32) -> f32 {
        let Anchor { photo, rect, .. } = scene.anchor;
        rect.y + (rect.height - self.whole_height(photo, scale)) / 2.0
    }

    /// Whole photos one to a row. Until they fill the width, the photos before
    /// and after each one show beside it.
    fn push_wholes(&self, tiles: &mut Vec<TileInstance>, scene: &Scene, look: Look) {
        let Anchor {
            photo: pinched,
            rect,
            gap,
            ..
        } = scene.anchor;
        let scale = self.whole_scale(scene);
        let own_top = self.whole_top(scene, scale);
        let middle = rect.x + rect.width / 2.0;
        let row = |photo: u32, top: f32, tiles: &mut Vec<TileInstance>| {
            let height = self.whole_height(photo, scale);
            let width = self.layout.width * scale;
            let (left, right) = if photo == pinched {
                (rect.x, rect.x + rect.width)
            } else {
                (middle - width / 2.0, middle + width / 2.0)
            };
            let beside = |x: f32, photo: u32| Rect {
                x,
                y: top,
                width: self.aspect(photo) * height,
                height,
            };
            if photo != pinched {
                self.push_photo(
                    tiles,
                    photo,
                    Rect {
                        x: left,
                        ..beside(left, photo)
                    },
                    look,
                );
            }
            let after = (photo + 1..self.photos()).scan(right + gap, |x, photo| {
                let place = beside(*x, photo);
                *x += place.width + gap;
                Some((photo, place))
            });
            for (photo, place) in after.take_while(|(_, place)| place.x < self.layout.width) {
                self.push_photo(tiles, photo, place, look);
            }
            let before = (0..photo).rev().scan(left - gap, |end, photo| {
                let place = beside(*end - self.aspect(photo) * height, photo);
                *end = place.x - gap;
                Some((photo, place))
            });
            for (photo, place) in before.take_while(|(_, place)| place.x + place.width > 0.0) {
                self.push_photo(tiles, photo, place, look);
            }
        };
        let end = (pinched..self.photos())
            .try_fold(own_top, |top, photo| {
                if top >= self.layout.height {
                    return Err(top);
                }
                row(photo, top, tiles);
                Ok(top + self.whole_height(photo, scale) + gap)
            })
            .unwrap_or_else(|top| top);
        let first = (0..pinched)
            .rev()
            .try_fold(own_top, |below, photo| {
                if below <= 0.0 {
                    return Err(below);
                }
                let top = below - gap - self.whole_height(photo, scale);
                row(photo, top, tiles);
                Ok(top)
            })
            .unwrap_or_else(|top| top);
        self.push_ground_around(tiles, first, end, look);
    }

    /// Clears what a fading level has above its first row and below its last.
    fn push_ground_around(&self, tiles: &mut Vec<TileInstance>, first: f32, end: f32, look: Look) {
        let (width, height) = (self.layout.width, self.layout.height);
        let bands = [(0.0, first.min(height)), (end.max(0.0), height)];
        for (top, bottom) in bands {
            if bottom > top {
                let rect = Rect {
                    x: 0.0,
                    y: top,
                    width,
                    height: bottom - top,
                };
                self.push_ground(
                    tiles,
                    rect,
                    Look {
                        margin: 0.0,
                        ..look
                    },
                );
            }
        }
    }

    fn push_ground(&self, tiles: &mut Vec<TileInstance>, rect: Rect, look: Look) {
        // The first layer is drawn over the background itself.
        if look.alpha < 1.0 {
            tiles.push(self.instance(rect, look, KIND_GROUND, [0.0; 4], 0, false));
        }
    }

    /// A tile where the layout rests, scrolled by `scroll`.
    pub(super) fn push_at_rest(&self, tiles: &mut Vec<TileInstance>, id: u32, scroll: f32) {
        let (x, y) = self.layout.origin(id, self.count);
        let (width, height) = self.layout.size(id, self.count);
        let rect = Rect {
            x,
            y: y - scroll,
            width,
            height,
        };
        let look = Look {
            radius: self.radius(id),
            alpha: 1.0,
            opacity: 1.0,
            margin: NO_MARGIN,
        };
        match id.checked_sub(self.folders) {
            Some(photo) => self.push_photo(tiles, photo, rect, look),
            None => self.push_folder(tiles, id, rect, look),
        }
    }

    fn is_selected(&self, id: u32) -> bool {
        self.selection == Some(id)
    }

    pub(super) fn instance(
        &self,
        rect: Rect,
        look: Look,
        kind: u32,
        uv: [f32; 4],
        layer: u32,
        is_selected: bool,
    ) -> TileInstance {
        let scale = self.scale;
        TileInstance {
            rect: [rect.x, rect.y, rect.width, rect.height].map(|value| value * scale),
            uv,
            layer,
            kind,
            selected: u32::from(is_selected),
            radius: look.radius * scale,
            alpha: look.alpha,
            opacity: look.opacity,
            margin: look.margin * scale,
            turned: 0,
        }
    }
}
