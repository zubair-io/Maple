//! Grid geometry. Photos are square tiles in columns: by default the Mac's
//! `PhotoGrid` (adaptive columns at least 180 pt wide, 4 pt apart, inside
//! 8 pt of padding, rounded corners), or a host's own [`Spacing`] such as the
//! phone's fixed columns with hairline gaps. Folders come first, as the apps'
//! `FolderTile` rows: 180 × 64 pt tiles 4 pt apart, packed from the left,
//! with a 12 pt gap above the photos. A host may also place the photos itself:
//! see [`crate::places`].

use std::ops::Range;
use std::sync::Arc;

use crate::places::Places;

pub const MIN_COLUMN: f32 = 180.0;
pub const GAP: f32 = 4.0;
pub const PADDING: f32 = 8.0;
pub const TILE_RADIUS: f32 = 4.0;
pub const FOLDER_WIDTH: f32 = 180.0;
pub const FOLDER_HEIGHT: f32 = 64.0;
pub const FOLDER_SECTION_GAP: f32 = 12.0;
pub const FOLDER_GAP: f32 = 4.0;
pub const FOLDER_RADIUS: f32 = 4.0;
/// Width over height of a photo whose shape is not known yet.
pub const TYPICAL_ASPECT: f32 = 1.5;

/// How photo tiles sit in the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spacing {
    /// A fixed column count, or `None` for adaptive columns at least
    /// [`MIN_COLUMN`] wide.
    pub columns: Option<u32>,
    pub gap: f32,
    pub padding: f32,
    pub radius: f32,
}

impl Spacing {
    pub const ADAPTIVE: Self = Self {
        columns: None,
        gap: GAP,
        padding: PADDING,
        radius: TILE_RADIUS,
    };
}

/// The pixels a host draws a folder tile into: the full width of an atlas
/// cell and the top rows of it, keeping the tile's 180 × 64 shape.
#[must_use]
pub fn folder_pixels(cell: u32) -> (u32, u32) {
    let height = (cell as f32 * FOLDER_HEIGHT / FOLDER_WIDTH).round() as u32;
    (cell, height.clamp(1, cell))
}

/// Where photos sit when each is whole and as wide as the screen, one to a row.
#[derive(Debug, Clone, PartialEq)]
struct WholeRows {
    /// Each photo's top below the first one's, then one more for the end. In
    /// `f64`, so a long folder's rows stay exact.
    tops: Vec<f64>,
}

impl WholeRows {
    fn height(&self, photo: u32, gap: f32) -> f32 {
        let photo = photo as usize;
        (self.tops[photo + 1] - self.tops[photo]) as f32 - gap
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Arrangement {
    Squares,
    Whole(WholeRows),
    Placed(Arc<Places>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub columns: u32,
    pub tile: f32,
    pub width: f32,
    pub height: f32,
    /// Items `0..folders` are folders; the rest are photos.
    pub folders: u32,
    /// Room kept below the last row, for bars that float over the grid.
    pub bottom_inset: f32,
    pub spacing: Spacing,
    pub folder_columns: u32,
    /// Places the first photo row leaves empty, so a pinched photo can land
    /// in the column under the fingers.
    pub skip: u32,
    /// Room above the first row for what the host scrolls with the grid.
    pub head: f32,
    arrangement: Arrangement,
}

impl Layout {
    /// `width` and `height` are the viewport in logical pixels.
    #[must_use]
    pub fn new(width: f32, height: f32) -> Self {
        Self::with_spacing(width, height, Spacing::ADAPTIVE)
    }

    #[must_use]
    pub fn with_spacing(width: f32, height: f32, spacing: Spacing) -> Self {
        let inner = (width - spacing.padding * 2.0).max(1.0);
        let gap = spacing.gap;
        let adaptive = ((inner + gap) / (MIN_COLUMN + gap)).floor() as u32;
        let columns = spacing.columns.unwrap_or(adaptive).max(1);
        let tile = (inner - gap * (columns - 1) as f32) / columns as f32;
        let tile = if spacing.columns.is_some() {
            tile
        } else {
            tile.floor()
        };
        let folder_columns =
            (((inner + FOLDER_GAP) / (FOLDER_WIDTH + FOLDER_GAP)).floor() as u32).max(1);
        Self {
            columns,
            tile: tile.max(1.0),
            width,
            height,
            folders: 0,
            bottom_inset: 0.0,
            spacing,
            folder_columns,
            skip: 0,
            head: 0.0,
            arrangement: Arrangement::Squares,
        }
    }

    /// Every photo whole and as wide as the viewport, one to a row. `aspects`
    /// holds each photo's width over its height.
    #[must_use]
    pub fn whole(width: f32, height: f32, spacing: Spacing, aspects: &[f32]) -> Self {
        let single = Spacing {
            columns: Some(1),
            radius: 0.0,
            ..spacing
        };
        let ends = aspects.iter().scan(0.0, |y, aspect| {
            *y += f64::from(width / aspect) + f64::from(spacing.gap);
            Some(*y)
        });
        Self {
            tile: width.max(1.0),
            arrangement: Arrangement::Whole(WholeRows {
                tops: std::iter::once(0.0).chain(ends).collect(),
            }),
            ..Self::with_spacing(width, height, single)
        }
    }

    /// The photos where the host put them.
    #[must_use]
    pub fn placed(width: f32, height: f32, spacing: Spacing, places: Arc<Places>) -> Self {
        Self {
            tile: places.typical(),
            arrangement: Arrangement::Placed(places),
            ..Self::with_spacing(width, height, spacing)
        }
    }

    #[must_use]
    pub fn is_whole(&self) -> bool {
        matches!(self.arrangement, Arrangement::Whole(_))
    }

    #[must_use]
    pub fn is_placed(&self) -> bool {
        matches!(self.arrangement, Arrangement::Placed(_))
    }

    /// Gives a photo in a whole layout its real shape. Returns how far the
    /// photos after it moved down.
    pub(crate) fn set_aspect(&mut self, photo: u32, aspect: f32) -> f32 {
        let (width, gap) = (self.width, self.spacing.gap);
        let Arrangement::Whole(whole) = &mut self.arrangement else {
            return 0.0;
        };
        let moved = width / aspect - whole.height(photo, gap);
        for top in &mut whole.tops[photo as usize + 1..] {
            *top += f64::from(moved);
        }
        moved
    }

    #[must_use]
    pub fn with_skip(self, skip: u32) -> Self {
        Self { skip, ..self }
    }

    #[must_use]
    pub fn with_folders(self, folders: u32) -> Self {
        Self { folders, ..self }
    }

    #[must_use]
    pub fn with_bottom_inset(self, bottom_inset: f32) -> Self {
        Self {
            bottom_inset: bottom_inset.max(0.0),
            ..self
        }
    }

    #[must_use]
    pub fn with_head(self, head: f32) -> Self {
        Self {
            head: head.max(0.0),
            ..self
        }
    }

    #[must_use]
    pub fn pitch(&self) -> f32 {
        self.tile + self.spacing.gap
    }

    fn padding(&self) -> f32 {
        self.spacing.padding
    }

    fn folder_pitch() -> f32 {
        FOLDER_HEIGHT + FOLDER_GAP
    }

    fn folder_width(&self) -> f32 {
        FOLDER_WIDTH.min(self.width - self.padding() * 2.0).max(1.0)
    }

    fn folder_rows(&self, count: u32) -> u32 {
        self.folders.min(count).div_ceil(self.folder_columns)
    }

    /// Where the first photo row starts in content coordinates.
    pub(crate) fn photo_top(&self, count: u32) -> f32 {
        if self.is_placed() {
            return self.head;
        }
        match self.folder_rows(count) {
            0 => self.head + self.padding(),
            rows => {
                self.head + self.padding() + rows as f32 * Self::folder_pitch() - FOLDER_GAP
                    + FOLDER_SECTION_GAP
            }
        }
    }

    fn photos(&self, count: u32) -> u32 {
        count - self.folders.min(count)
    }

    #[must_use]
    pub fn rows(&self, count: u32) -> u32 {
        if let Arrangement::Placed(places) = &self.arrangement {
            return places.line_count();
        }
        match self.photos(count) {
            0 => self.folder_rows(count),
            photos => self.folder_rows(count) + (photos + self.skip).div_ceil(self.columns),
        }
    }

    fn row_top(&self, row: u32, count: u32) -> f32 {
        let folder_rows = self.folder_rows(count);
        if row < folder_rows {
            self.head + self.padding() + row as f32 * Self::folder_pitch()
        } else {
            let row = row - folder_rows;
            self.photo_top(count)
                + match &self.arrangement {
                    Arrangement::Whole(whole) => whole.tops[row as usize] as f32,
                    Arrangement::Placed(places) => places.line_top(row),
                    Arrangement::Squares => row as f32 * self.pitch(),
                }
        }
    }

    fn row_height(&self, row: u32, count: u32) -> f32 {
        let folder_rows = self.folder_rows(count);
        match &self.arrangement {
            _ if row < folder_rows => FOLDER_HEIGHT,
            Arrangement::Whole(whole) => whole.height(row - folder_rows, self.spacing.gap),
            Arrangement::Placed(places) => places.line_height(row),
            Arrangement::Squares => self.tile,
        }
    }

    /// The row whose band (tile plus the gap below it) holds `y`.
    fn row_at(&self, y: f32, count: u32) -> u32 {
        let folder_rows = self.folder_rows(count);
        let photo_top = self.photo_top(count);
        if y < photo_top {
            let row = ((y - self.head - self.padding()) / Self::folder_pitch())
                .floor()
                .max(0.0) as u32;
            row.min(folder_rows.saturating_sub(1))
        } else {
            let below = y - photo_top;
            folder_rows
                + match &self.arrangement {
                    Arrangement::Whole(whole) => {
                        let started = whole.tops.partition_point(|top| *top <= f64::from(below));
                        started.saturating_sub(1) as u32
                    }
                    Arrangement::Placed(places) => places.line_at(below),
                    Arrangement::Squares => (below / self.pitch()).floor() as u32,
                }
        }
    }

    #[must_use]
    pub fn content_height(&self, count: u32) -> f32 {
        if let Arrangement::Placed(places) = &self.arrangement {
            return self.head + places.height() + self.bottom_inset;
        }
        match self.rows(count) {
            0 if self.head > 0.0 => self.head + self.bottom_inset,
            0 => 0.0,
            rows => {
                let last = rows - 1;
                self.row_top(last, count)
                    + self.row_height(last, count)
                    + self.padding()
                    + self.bottom_inset
            }
        }
    }

    #[must_use]
    pub fn max_scroll(&self, count: u32) -> f32 {
        (self.content_height(count) - self.height).max(0.0)
    }

    /// Rows that intersect the viewport at `scroll`.
    #[must_use]
    pub fn visible_rows(&self, scroll: f32, count: u32) -> Range<u32> {
        let rows = self.rows(count);
        let top = self.row_at(scroll, count);
        let bottom = self.row_at(scroll + self.height, count) + 1;
        top.min(rows)..bottom.min(rows)
    }

    /// Rows that fit on one screen at the densest row height there is, at
    /// least one.
    #[must_use]
    pub fn page_rows(&self) -> u32 {
        if self.is_whole() {
            return ((self.height / (self.width / TYPICAL_ASPECT)).ceil() as u32).max(1);
        }
        if let Arrangement::Placed(places) = &self.arrangement {
            return ((self.height / places.typical()).ceil() as u32).max(1);
        }
        self.page_rows_with(self.folders)
    }

    fn page_rows_with(&self, folders: u32) -> u32 {
        let pitch = if folders > 0 {
            Self::folder_pitch().min(self.pitch())
        } else {
            self.pitch()
        };
        ((self.height / pitch).ceil() as u32).max(1)
    }

    /// The most square tiles on screen at once in any folder, folders
    /// included: what the atlas must hold. Counts a partial row at the top and
    /// the bottom as well as the full ones.
    #[must_use]
    pub fn max_visible_with_folders(&self) -> u32 {
        self.columns.max(self.folder_columns) * (self.page_rows_with(1) + 1)
    }

    #[must_use]
    pub fn items_in_rows(&self, rows: Range<u32>, count: u32) -> Range<u32> {
        if let Arrangement::Placed(places) = &self.arrangement {
            return places.line_start(rows.start)..places.line_start(rows.end);
        }
        let item_at = |row: u32| {
            let folder_rows = self.folder_rows(count);
            let folders = self.folders.min(count);
            if row <= folder_rows {
                (row * self.folder_columns).min(folders)
            } else {
                folders + ((row - folder_rows) * self.columns).saturating_sub(self.skip)
            }
        };
        item_at(rows.start).min(count)..item_at(rows.end).min(count)
    }

    fn row_of(&self, index: u32, count: u32) -> (u32, u32) {
        let folders = self.folders.min(count);
        if let Arrangement::Placed(places) = &self.arrangement {
            let line = places.line_of(index);
            (line, index - places.line_start(line))
        } else if index < folders {
            (index / self.folder_columns, index % self.folder_columns)
        } else {
            let place = index - folders + self.skip;
            (
                self.folder_rows(count) + place / self.columns,
                place % self.columns,
            )
        }
    }

    /// Top-left of `index` in content coordinates.
    #[must_use]
    pub fn origin(&self, index: u32, count: u32) -> (f32, f32) {
        if let Arrangement::Placed(places) = &self.arrangement {
            let rect = places.rect(index).unwrap_or_default();
            return (rect.x, self.head + rect.y);
        }
        let (row, column) = self.row_of(index, count);
        let left = if index < self.folders.min(count) {
            self.padding() + column as f32 * (self.folder_width() + FOLDER_GAP)
        } else if self.is_whole() {
            0.0
        } else {
            self.padding() + column as f32 * self.pitch()
        };
        (left, self.row_top(row, count))
    }

    /// Width and height of `index`.
    #[must_use]
    pub fn size(&self, index: u32, count: u32) -> (f32, f32) {
        if let Arrangement::Placed(places) = &self.arrangement {
            let rect = places.rect(index).unwrap_or_default();
            return (rect.width, rect.height);
        }
        if index < self.folders.min(count) {
            (self.folder_width(), FOLDER_HEIGHT)
        } else {
            let (row, _) = self.row_of(index, count);
            (self.tile, self.row_height(row, count))
        }
    }

    /// The photo nearest a point in content coordinates; `None` without any.
    #[must_use]
    pub fn nearest_photo(&self, x: f32, y: f32, count: u32) -> Option<u32> {
        let photos = self.photos(count).checked_sub(1)?;
        if let Arrangement::Placed(places) = &self.arrangement {
            return places.nearest_on_line(places.line_at(y - self.head), x);
        }
        let row = self.row_at(y.max(self.photo_top(count)), count) - self.folder_rows(count);
        let column = ((x - self.padding()) / self.pitch()).max(0.0) as u32;
        let place = row * self.columns + column.min(self.columns - 1);
        Some(place.saturating_sub(self.skip).min(photos))
    }

    /// The item `columns` across or `rows` down from `index`. Across moves
    /// run on through the rows; a move down into a shorter row lands on its
    /// last item.
    #[must_use]
    pub fn step(&self, index: u32, columns: i32, rows: i32, count: u32) -> u32 {
        let last = i64::from(count.saturating_sub(1));
        if rows == 0 {
            return (i64::from(index) + i64::from(columns)).clamp(0, last) as u32;
        }
        let (row, column) = self.row_of(index.min(count.saturating_sub(1)), count);
        let last_row = i64::from(self.rows(count).saturating_sub(1));
        let target = (i64::from(row) + i64::from(rows)).clamp(0, last_row) as u32;
        if let Arrangement::Placed(places) = &self.arrangement {
            let (left, _) = self.origin(index, count);
            let (width, _) = self.size(index, count);
            return places
                .nearest_on_line(target, left + width / 2.0)
                .unwrap_or(index);
        }
        let items = self.items_in_rows(target..target + 1, count);
        let skipped = if target == self.folder_rows(count) {
            self.skip
        } else {
            0
        };
        (items.start + column.saturating_sub(skipped)).min(items.end.saturating_sub(1))
    }

    /// The item under a point in content coordinates, if any.
    #[must_use]
    pub fn hit(&self, x: f32, y: f32, count: u32) -> Option<u32> {
        if y < self.head || count == 0 {
            return None;
        }
        let row = self.row_at(y, count);
        let items = self.items_in_rows(row..row + 1, count);
        items.clone().find(|&index| {
            let (left, top) = self.origin(index, count);
            let (width, height) = self.size(index, count);
            x >= left && x < left + width && y >= top && y < top + height
        })
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
