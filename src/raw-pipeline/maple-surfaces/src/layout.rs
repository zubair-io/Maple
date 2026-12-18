//! Grid geometry. Photos are square tiles in columns: by default the Mac's
//! `PhotoGrid` (adaptive columns at least 180 pt wide, 4 pt apart, inside
//! 8 pt of padding, rounded corners), or a host's own [`Spacing`] such as the
//! phone's fixed columns with hairline gaps. Folders come first, as the apps'
//! `FolderTile` rows: 180 × 64 pt tiles 4 pt apart, packed from the left,
//! with a 12 pt gap above the photos.

use std::ops::Range;

pub const MIN_COLUMN: f32 = 180.0;
pub const GAP: f32 = 4.0;
pub const PADDING: f32 = 8.0;
pub const TILE_RADIUS: f32 = 4.0;
pub const FOLDER_WIDTH: f32 = 180.0;
pub const FOLDER_HEIGHT: f32 = 64.0;
pub const FOLDER_SECTION_GAP: f32 = 12.0;
pub const FOLDER_GAP: f32 = 4.0;
pub const FOLDER_RADIUS: f32 = 4.0;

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

#[derive(Debug, Clone, Copy, PartialEq)]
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
        }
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
    fn photo_top(&self, count: u32) -> f32 {
        match self.folder_rows(count) {
            0 => self.padding(),
            rows => {
                self.padding() + rows as f32 * Self::folder_pitch() - FOLDER_GAP
                    + FOLDER_SECTION_GAP
            }
        }
    }

    fn photos(&self, count: u32) -> u32 {
        count - self.folders.min(count)
    }

    #[must_use]
    pub fn rows(&self, count: u32) -> u32 {
        self.folder_rows(count) + self.photos(count).div_ceil(self.columns)
    }

    fn row_top(&self, row: u32, count: u32) -> f32 {
        let folder_rows = self.folder_rows(count);
        if row < folder_rows {
            self.padding() + row as f32 * Self::folder_pitch()
        } else {
            self.photo_top(count) + (row - folder_rows) as f32 * self.pitch()
        }
    }

    fn row_height(&self, row: u32, count: u32) -> f32 {
        if row < self.folder_rows(count) {
            FOLDER_HEIGHT
        } else {
            self.tile
        }
    }

    /// The row whose band (tile plus the gap below it) holds `y`.
    fn row_at(&self, y: f32, count: u32) -> u32 {
        let folder_rows = self.folder_rows(count);
        let photo_top = self.photo_top(count);
        if y < photo_top {
            let row = ((y - self.padding()) / Self::folder_pitch())
                .floor()
                .max(0.0) as u32;
            row.min(folder_rows.saturating_sub(1))
        } else {
            folder_rows + ((y - photo_top) / self.pitch()).floor() as u32
        }
    }

    #[must_use]
    pub fn content_height(&self, count: u32) -> f32 {
        match self.rows(count) {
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
        let pitch = if self.folders > 0 {
            Self::folder_pitch().min(self.pitch())
        } else {
            self.pitch()
        };
        ((self.height / pitch).ceil() as u32).max(1)
    }

    /// The most tiles that can be on screen at once: a partial row at the top
    /// and the bottom as well as the full ones.
    #[must_use]
    pub fn max_visible(&self) -> u32 {
        let columns = if self.folders > 0 {
            self.columns.max(self.folder_columns)
        } else {
            self.columns
        };
        columns * (self.page_rows() + 1)
    }

    /// The most tiles on screen at once in any folder, folders included: what
    /// the atlas must hold.
    #[must_use]
    pub fn max_visible_with_folders(&self) -> u32 {
        self.with_folders(1).max_visible()
    }

    #[must_use]
    pub fn items_in_rows(&self, rows: Range<u32>, count: u32) -> Range<u32> {
        let item_at = |row: u32| {
            let folder_rows = self.folder_rows(count);
            let folders = self.folders.min(count);
            if row <= folder_rows {
                (row * self.folder_columns).min(folders)
            } else {
                folders + (row - folder_rows) * self.columns
            }
        };
        item_at(rows.start).min(count)..item_at(rows.end).min(count)
    }

    fn row_of(&self, index: u32, count: u32) -> (u32, u32) {
        let folders = self.folders.min(count);
        if index < folders {
            (index / self.folder_columns, index % self.folder_columns)
        } else {
            let photo = index - folders;
            (
                self.folder_rows(count) + photo / self.columns,
                photo % self.columns,
            )
        }
    }

    /// Top-left of `index` in content coordinates.
    #[must_use]
    pub fn origin(&self, index: u32, count: u32) -> (f32, f32) {
        let (row, column) = self.row_of(index, count);
        let column_pitch = if index < self.folders.min(count) {
            self.folder_width() + FOLDER_GAP
        } else {
            self.pitch()
        };
        (
            self.padding() + column as f32 * column_pitch,
            self.row_top(row, count),
        )
    }

    /// Width and height of `index`.
    #[must_use]
    pub fn size(&self, index: u32, count: u32) -> (f32, f32) {
        if index < self.folders.min(count) {
            (self.folder_width(), FOLDER_HEIGHT)
        } else {
            (self.tile, self.tile)
        }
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
        let items = self.items_in_rows(target..target + 1, count);
        (items.start + column).min(items.end.saturating_sub(1))
    }

    /// The item under a point in content coordinates, if any.
    #[must_use]
    pub fn hit(&self, x: f32, y: f32, count: u32) -> Option<u32> {
        if x < self.padding() || y < self.padding() || count == 0 {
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
mod tests {
    use super::*;

    #[test]
    fn columns_match_the_mac_adaptive_grid() {
        let layout = Layout::new(1440.0 - 220.0, 900.0);
        assert_eq!(layout.columns, 6);
        assert_eq!(Layout::new(100.0, 100.0).columns, 1);
    }

    #[test]
    fn visible_rows_cover_the_viewport() {
        let layout = Layout::new(800.0, 600.0);
        let rows = layout.visible_rows(0.0, 1_000);
        assert_eq!(rows.start, 0);
        assert!(rows.end as f32 * layout.pitch() + PADDING >= 600.0);
    }

    #[test]
    fn hit_skips_gaps_and_padding() {
        let layout = Layout::new(800.0, 600.0);
        assert_eq!(layout.hit(PADDING + 1.0, PADDING + 1.0, 10), Some(0));
        assert_eq!(
            layout.hit(PADDING + layout.tile + 1.0, PADDING + 1.0, 10),
            None
        );
        assert_eq!(layout.hit(1.0, 1.0, 10), None);
        let (x, y) = layout.origin(layout.columns, 10);
        assert_eq!(layout.hit(x + 1.0, y + 1.0, 10), Some(layout.columns));
        assert_eq!(layout.hit(x + 1.0, y + 1.0, layout.columns), None);
    }

    #[test]
    fn folders_sit_in_short_rows_above_the_photos() {
        let layout = Layout::new(800.0, 600.0).with_folders(5);
        let count = 5 + 10;
        let columns = layout.columns;
        assert_eq!(layout.origin(0, count), (PADDING, PADDING));
        assert_eq!(layout.size(0, count), (FOLDER_WIDTH, FOLDER_HEIGHT));
        assert_eq!(layout.origin(1, count).0, PADDING + FOLDER_WIDTH + GAP);
        let folder_rows = 5_u32.div_ceil(columns);
        let photo_top =
            PADDING + folder_rows as f32 * (FOLDER_HEIGHT + GAP) - GAP + FOLDER_SECTION_GAP;
        assert_eq!(layout.origin(5, count), (PADDING, photo_top));
        assert_eq!(layout.size(5, count), (layout.tile, layout.tile));
        assert_eq!(
            layout.hit(PADDING + 1.0, PADDING + FOLDER_HEIGHT + 1.0, count),
            None
        );
        assert_eq!(layout.hit(PADDING + 1.0, photo_top + 1.0, count), Some(5));
        assert_eq!(layout.items_in_rows(0..folder_rows, count), 0..5);
        assert_eq!(
            layout.items_in_rows(folder_rows..folder_rows + 1, count),
            5..5 + columns
        );
    }

    #[test]
    fn moving_down_from_folders_reaches_the_photos() {
        let layout = Layout::new(800.0, 600.0).with_folders(2);
        let count = 2 + 20;
        assert_eq!(layout.step(1, 0, 1, count), 3);
        assert_eq!(layout.step(2 + layout.columns - 1, 0, -1, count), 1);
        assert_eq!(layout.step(1, 1, 0, count), 2);
    }

    #[test]
    fn bottom_inset_lets_the_last_row_scroll_clear() {
        let plain = Layout::new(800.0, 600.0);
        let inset = plain.with_bottom_inset(80.0);
        assert_eq!(inset.max_scroll(100), plain.max_scroll(100) + 80.0);
    }

    #[test]
    fn folder_pixels_keep_the_tile_shape() {
        assert_eq!(folder_pixels(320), (320, 114));
    }

    #[test]
    fn fixed_columns_fill_the_width_with_hairline_gaps() {
        let phone = Spacing {
            columns: Some(3),
            gap: 2.0,
            padding: 2.0,
            radius: 0.0,
        };
        let layout = Layout::with_spacing(390.0, 844.0, phone).with_folders(3);
        assert_eq!(layout.columns, 3);
        assert_eq!(layout.folder_columns, 2);
        let count = 3 + 9;
        let (x, _) = layout.origin(3 + 2, count);
        assert!((x + layout.tile - (390.0 - 2.0)).abs() < 0.01);
        assert_eq!(
            layout.origin(2, count),
            (2.0, 2.0 + FOLDER_HEIGHT + FOLDER_GAP)
        );
        assert_eq!(layout.step(0, 0, 1, count), 2);
    }
}
