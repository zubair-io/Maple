//! Grid geometry, matching the Mac's `PhotoGrid`: adaptive columns at least
//! 180 pt wide, 4 pt apart, inside 8 pt of padding, square tiles.

use std::ops::Range;

pub const MIN_COLUMN: f32 = 180.0;
pub const GAP: f32 = 4.0;
pub const PADDING: f32 = 8.0;
pub const TILE_RADIUS: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub columns: u32,
    pub tile: f32,
    pub width: f32,
    pub height: f32,
}

impl Layout {
    /// `width` and `height` are the viewport in logical pixels.
    #[must_use]
    pub fn new(width: f32, height: f32) -> Self {
        let inner = (width - PADDING * 2.0).max(1.0);
        let columns = (((inner + GAP) / (MIN_COLUMN + GAP)).floor() as u32).max(1);
        let tile = ((inner - GAP * (columns - 1) as f32) / columns as f32)
            .floor()
            .max(1.0);
        Self {
            columns,
            tile,
            width,
            height,
        }
    }

    #[must_use]
    pub fn pitch(&self) -> f32 {
        self.tile + GAP
    }

    #[must_use]
    pub fn rows(&self, count: u32) -> u32 {
        count.div_ceil(self.columns)
    }

    #[must_use]
    pub fn content_height(&self, count: u32) -> f32 {
        let rows = self.rows(count);
        if rows == 0 {
            return 0.0;
        }
        PADDING * 2.0 + rows as f32 * self.tile + (rows - 1) as f32 * GAP
    }

    #[must_use]
    pub fn max_scroll(&self, count: u32) -> f32 {
        (self.content_height(count) - self.height).max(0.0)
    }

    /// Rows that intersect the viewport at `scroll`.
    #[must_use]
    pub fn visible_rows(&self, scroll: f32, count: u32) -> Range<u32> {
        let rows = self.rows(count);
        let top = ((scroll - PADDING) / self.pitch()).floor().max(0.0) as u32;
        let bottom = ((scroll + self.height - PADDING) / self.pitch())
            .ceil()
            .max(0.0) as u32;
        top.min(rows)..bottom.min(rows)
    }

    /// Rows that fit on one screen, at least one.
    #[must_use]
    pub fn page_rows(&self) -> u32 {
        ((self.height / self.pitch()).ceil() as u32).max(1)
    }

    /// The most tiles that can be on screen at once: a partial row at the top
    /// and the bottom as well as the full ones.
    #[must_use]
    pub fn max_visible(&self) -> u32 {
        self.columns * (self.page_rows() + 1)
    }

    #[must_use]
    pub fn items_in_rows(&self, rows: Range<u32>, count: u32) -> Range<u32> {
        (rows.start * self.columns).min(count)..(rows.end * self.columns).min(count)
    }

    /// Top-left of `index` in content coordinates.
    #[must_use]
    pub fn origin(&self, index: u32) -> (f32, f32) {
        let row = index / self.columns;
        let column = index % self.columns;
        (
            PADDING + column as f32 * self.pitch(),
            PADDING + row as f32 * self.pitch(),
        )
    }

    /// The item under a point in content coordinates, if any.
    #[must_use]
    pub fn hit(&self, x: f32, y: f32, count: u32) -> Option<u32> {
        let local_x = x - PADDING;
        let local_y = y - PADDING;
        if local_x < 0.0 || local_y < 0.0 {
            return None;
        }
        let column = (local_x / self.pitch()).floor() as u32;
        let row = (local_y / self.pitch()).floor() as u32;
        let inside = local_x - column as f32 * self.pitch() < self.tile
            && local_y - row as f32 * self.pitch() < self.tile;
        let index = row * self.columns + column;
        (inside && column < self.columns && index < count).then_some(index)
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
        let (x, y) = layout.origin(layout.columns);
        assert_eq!(layout.hit(x + 1.0, y + 1.0, 10), Some(layout.columns));
        assert_eq!(layout.hit(x + 1.0, y + 1.0, layout.columns), None);
    }
}
