//! Everything the grid decides, with no GPU or platform code.

use std::collections::HashMap;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use bytemuck::Pod;
use bytemuck::Zeroable;

use crate::atlas::AtlasShape;
use crate::atlas::SlotAllocator;
use crate::atlas::Tile;
use crate::labels::Labels;
use crate::layout::Layout;
use crate::layout::Spacing;
use crate::marks::Mark;
use crate::marks::TileLook;
use crate::marks::MOST_MARKS;
use crate::places::Places;
use crate::wholes::WholeShape;
use crate::wholes::Wholes;

#[path = "grid_labels.rs"]
mod labelling;
#[path = "grid_loading.rs"]
mod loading;
#[path = "grid_pinch.rs"]
mod pinch;
#[path = "grid_places.rs"]
mod placing;
#[path = "zoom_scene.rs"]
mod scene;
#[path = "grid_zoom.rs"]
mod zooming;

/// Slots kept beyond the wanted tiles. Decodes in flight never exceed it,
/// and the wanted tiles never exceed the rest, so every delivered tile finds
/// a slot.
pub const SPARE_SLOTS: u32 = 16;

pub use crate::contract::KIND_FAILED;
pub use crate::contract::KIND_FRAME;
pub use crate::contract::KIND_GROUND;
pub use crate::contract::KIND_IMAGE;
pub use crate::contract::KIND_LABEL;
pub use crate::contract::KIND_LOADING;
pub use crate::contract::KIND_MARK;
pub use crate::contract::KIND_WHOLE;

/// One tile as the shader reads it. `rect` is x, y, width, height in device
/// pixels from the viewport's top left.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct TileInstance {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub layer: u32,
    pub kind: u32,
    pub selected: u32,
    /// Corner radius in device pixels.
    pub radius: f32,
    /// How opaque the tile's layout is, over the one drawn before it.
    pub alpha: f32,
    /// How visible the tile is against the background.
    pub opacity: f32,
    /// Device pixels right of and below the tile that are painted in the
    /// background colour with it, so a layout covers all of what it fades
    /// over; negative for a tile that leaves what is around it alone.
    pub margin: f32,
    /// The picture lies on its side in the atlas.
    pub turned: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GridStats {
    pub loaded: usize,
    pub in_flight: usize,
    pub failed: usize,
    pub delivered: u64,
    pub evicted: u64,
    pub skipped_before_start: u64,
    pub used_bytes: usize,
}

/// Atlas slots a host must provide so every tile of a `width` × `height`
/// (logical pixels) viewport can be on the GPU at once. Prefetch uses
/// whatever is left over.
#[must_use]
pub fn slots_needed(width: f32, height: f32) -> u32 {
    Layout::new(width, height).max_visible_with_folders() + SPARE_SLOTS
}

pub struct GridModel {
    shape: AtlasShape,
    count: u32,
    folders: u32,
    bottom_inset: f32,
    top_inset: f32,
    spacing: Spacing,
    layout: Layout,
    scale: f32,
    scroll: f32,
    overscroll: f32,
    selection: Option<u32>,
    shown_rows: Range<u32>,
    wanted: Vec<u32>,
    next_wanted: Vec<u32>,
    cursor: usize,
    keep: Range<u32>,
    tile_of: HashMap<u32, Tile>,
    slots: SlotAllocator,
    /// Loaded with a stand-in; the sharp tile is still to come.
    previews: HashSet<u32>,
    in_flight: HashSet<u32>,
    /// Started, but now waiting for a download or a retry.
    waiting: HashSet<u32>,
    failed: HashSet<u32>,
    stats: GridStats,
    dirty: bool,
    zoom: zooming::Zoom,
    /// Each photo's width over its height; 0 until the host tells it.
    aspects: Vec<f32>,
    wholes: Wholes,
    moved: bool,
    /// Room above the photos for what the host scrolls with them.
    head: f32,
    places: Option<Arc<Places>>,
    /// The photo held through resizes and new plans until the reader moves on,
    /// so that turning a device and back ends where it began.
    held: Option<placing::Held>,
    labels: Labels,
    looks: HashMap<u32, TileLook>,
    /// Points a checked photo draws back from its outline.
    frame_inset: f32,
    marks: [Option<Mark>; MOST_MARKS as usize],
}

impl GridModel {
    #[must_use]
    pub fn new(shape: AtlasShape) -> Self {
        Self {
            shape,
            count: 0,
            folders: 0,
            bottom_inset: 0.0,
            top_inset: 0.0,
            spacing: Spacing::ADAPTIVE,
            layout: Layout::new(1.0, 1.0),
            scale: 1.0,
            scroll: 0.0,
            overscroll: 0.0,
            selection: None,
            shown_rows: 0..0,
            wanted: Vec::new(),
            next_wanted: Vec::new(),
            cursor: 0,
            keep: 0..0,
            tile_of: HashMap::with_capacity(shape.capacity() as usize),
            slots: SlotAllocator::new(shape),
            previews: HashSet::new(),
            in_flight: HashSet::with_capacity(SPARE_SLOTS as usize),
            waiting: HashSet::new(),
            failed: HashSet::new(),
            stats: GridStats::default(),
            dirty: true,
            zoom: zooming::Zoom::new(),
            aspects: Vec::new(),
            wholes: Wholes::new(WholeShape::for_width(1)),
            moved: false,
            head: 0.0,
            places: None,
            held: None,
            labels: Labels::default(),
            looks: HashMap::new(),
            frame_inset: 0.0,
            marks: [None; MOST_MARKS as usize],
        }
    }

    #[must_use]
    pub fn shape(&self) -> AtlasShape {
        self.shape
    }

    /// Starts over with `folders` folder tiles followed by `photos` photos;
    /// results still in flight are ignored.
    pub fn set_items(&mut self, folders: u32, photos: u32) {
        let mut before = std::mem::replace(self, Self::new(self.shape));
        self.set_from(&mut before, folders, photos);
        self.relevel(before.layout.width, before.layout.height);
        self.refresh();
    }

    fn set_from(&mut self, before: &mut Self, folders: u32, photos: u32) {
        self.scale = before.scale;
        self.bottom_inset = before.bottom_inset;
        self.top_inset = before.top_inset;
        self.spacing = before.spacing;
        self.head = before.head;
        self.places.clone_from(&before.places);
        self.labels = std::mem::take(&mut before.labels);
        self.marks = before.marks;
        self.frame_inset = before.frame_inset;
        self.folders = folders;
        self.count = folders.saturating_add(photos);
        self.zoom = before.zoom.restarted();
        self.wholes = Wholes::new(before.wholes.shape());
    }

    #[must_use]
    pub fn folders(&self) -> u32 {
        self.folders
    }

    /// Keeps `inset` logical pixels free below the last row, so it can scroll
    /// clear of a bar floating over the bottom of the grid.
    pub fn set_bottom_inset(&mut self, inset: f32) {
        self.bottom_inset = inset.max(0.0);
        self.layout.bottom_inset = self.bottom_inset;
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.dirty = true;
        self.shown_rows = 0..0;
        self.refresh();
    }

    /// The height of what the host shows above the first row and scrolls with
    /// it, so a pinch near the top can end with that in view.
    pub fn set_top_inset(&mut self, inset: f32) {
        self.top_inset = inset.max(0.0);
    }

    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn set_viewport(&mut self, width: f32, height: f32, scale: f32) {
        let scale = scale.max(0.5);
        if (width, height, scale) == (self.layout.width, self.layout.height, self.scale) {
            return;
        }
        let held = self.held(Some).filter(|_| self.places.is_some());
        self.scale = scale;
        self.relevel(width, height);
        self.labels.fit(height, scale);
        let whole_shape = WholeShape::for_width(self.device_size().0);
        if whole_shape != self.wholes.shape() {
            self.wholes = Wholes::new(whole_shape);
        }
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.shown_rows = 0..0;
        self.refresh();
        self.hold(held);
    }

    /// How photo tiles sit in the grid. A fixed column count is capped at
    /// what the atlas can hold on screen at once.
    pub fn set_spacing(&mut self, spacing: Spacing) {
        let held = self.held(Some).filter(|_| self.places.is_some());
        self.spacing = spacing;
        self.relevel(self.layout.width, self.layout.height);
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.shown_rows = 0..0;
        self.dirty = true;
        self.refresh();
        self.hold(held);
    }

    /// The viewport size in device pixels.
    #[must_use]
    pub fn device_size(&self) -> (u32, u32) {
        (
            (self.layout.width * self.scale).round().max(1.0) as u32,
            (self.layout.height * self.scale).round().max(1.0) as u32,
        )
    }

    #[must_use]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    #[must_use]
    pub fn content_height(&self) -> f32 {
        self.layout.content_height(self.count)
    }

    #[must_use]
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Ignored while fingers pinch the grid, which then moves by itself.
    pub fn set_scroll(&mut self, scroll: f32) {
        if self.zoom.is_pinching() {
            return;
        }
        let clamped = scroll.clamp(0.0, self.layout.max_scroll(self.count));
        if clamped != self.scroll {
            self.held = self.held.filter(|held| !held.is_left_at(clamped));
            self.scroll = clamped;
            self.dirty = true;
            self.refresh();
        }
    }

    /// How far a host's scroller is pulled past the top (negative) or the
    /// bottom (positive) edge, as an elastic bounce shows it. The tiles are
    /// drawn that far off; what to load still follows the clamped scroll.
    pub fn set_overscroll(&mut self, overscroll: f32) {
        let finite = if overscroll.is_finite() {
            overscroll
        } else {
            0.0
        };
        if finite != self.overscroll && !self.zoom.is_pinching() {
            self.overscroll = finite;
            self.dirty = true;
        }
    }

    #[must_use]
    pub fn overscroll(&self) -> f32 {
        self.overscroll
    }

    /// Recomputes what to load and what to keep when the shown rows change:
    /// on-screen first, then a page ahead, then a page behind, nearest first.
    /// Both lists are reused, so scrolling allocates nothing.
    fn refresh(&mut self) {
        if self.zoom.is_pinching() {
            self.refresh_pinch();
            return;
        }
        let shown = self.layout.visible_rows(self.scroll, self.count);
        if shown == self.shown_rows {
            return;
        }
        self.shown_rows = shown.clone();
        self.dirty = true;
        let rows = self.layout.rows(self.count);
        let page = self.layout.page_rows();
        let ahead = shown.end..(shown.end + page).min(rows);
        let behind = shown.start.saturating_sub(page)..shown.start;
        let pinnable = self.shape.capacity().saturating_sub(SPARE_SLOTS) as usize;
        let wanted = self
            .layout
            .items_in_rows(shown, self.count)
            .chain(self.layout.items_in_rows(ahead, self.count))
            .chain(self.layout.items_in_rows(behind, self.count).rev())
            .take(pinnable);
        self.next_wanted.clear();
        self.next_wanted.extend(wanted);
        self.take_next_wanted();
        let shown = self.shown_items();
        if self.layout.is_whole() && shown.end > self.folders {
            let middle = (shown.start.max(self.folders) + shown.end - 1) / 2;
            self.want_wholes(middle - self.folders);
        } else if self.layout.is_placed() {
            self.want_large();
        } else {
            self.wholes.want(std::iter::empty());
        }
    }

    fn take_next_wanted(&mut self) {
        self.keep = contiguous_span(&self.next_wanted);
        let skipped = self.wanted[self.cursor.min(self.wanted.len())..]
            .iter()
            .filter(|id| !self.keep.contains(id) && self.needs_load(**id))
            .count();
        self.stats.skipped_before_start += skipped as u64;
        std::mem::swap(&mut self.wanted, &mut self.next_wanted);
        self.cursor = 0;
    }

    /// Replaces `tiles` with the tiles on screen, ready for the renderer.
    /// The caller keeps `tiles` between frames, so drawing allocates nothing.
    pub fn fill_instances(&self, tiles: &mut Vec<TileInstance>) {
        tiles.clear();
        if self.is_zooming() {
            self.fill_zoom(tiles);
            return;
        }
        for id in self
            .layout
            .items_in_rows(self.shown_rows.clone(), self.count)
        {
            self.push_at_rest(tiles, id, self.scroll + self.overscroll);
        }
        self.push_labels(tiles, self.scroll + self.overscroll);
    }

    fn radius(&self, id: u32) -> f32 {
        if id < self.folders {
            crate::layout::FOLDER_RADIUS
        } else {
            self.layout.spacing.radius
        }
    }

    /// Selects the tile under a viewport point (logical pixels).
    pub fn click(&mut self, x: f32, y: f32) -> Option<u32> {
        if self.zoom.is_pinching() {
            return None;
        }
        let hit = self
            .layout
            .hit(x, y + self.scroll + self.overscroll, self.count);
        if hit != self.selection {
            self.selection = hit;
            self.dirty = true;
        }
        hit
    }

    #[must_use]
    pub fn selection(&self) -> Option<u32> {
        self.selection
    }

    /// Moves the selection by columns and rows and scrolls it into view.
    pub fn move_selection(&mut self, columns: i32, rows: i32) -> Option<u32> {
        if self.count == 0 {
            return None;
        }
        let next = match self.selection {
            Some(current) => self.layout.step(current, columns, rows, self.count),
            None => 0,
        };
        self.select(next)
    }

    /// Selects a tile and scrolls it into view, such as the photo a viewer
    /// was showing when the grid comes back.
    pub fn select(&mut self, id: u32) -> Option<u32> {
        if id >= self.count {
            return None;
        }
        self.selection = Some(id);
        self.dirty = true;
        let (_, top) = self.layout.origin(id, self.count);
        let bottom = top + self.layout.size(id, self.count).1;
        let margin = self.layout.spacing.padding;
        if top - margin < self.scroll {
            self.set_scroll(top - margin);
        } else if bottom + margin + self.bottom_inset > self.scroll + self.layout.height {
            self.set_scroll(bottom + margin + self.bottom_inset - self.layout.height);
        }
        Some(id)
    }

    /// Draws again even though no photo changed, such as in other colours.
    pub fn redraw(&mut self) {
        self.dirty = true;
    }

    /// True once after anything that changes the picture.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// The square whole photos have to fit in, and how many are kept.
    #[must_use]
    pub fn whole_shape(&self) -> WholeShape {
        self.wholes.shape()
    }

    #[must_use]
    pub fn stats(&self) -> GridStats {
        GridStats {
            loaded: self.tile_of.len(),
            in_flight: self.in_flight.len(),
            failed: self.failed.len(),
            used_bytes: self.tile_of.len() * self.shape.cell_bytes(),
            ..self.stats
        }
    }

    #[must_use]
    pub fn shown_items(&self) -> Range<u32> {
        self.layout
            .items_in_rows(self.shown_rows.clone(), self.count)
    }
}

/// The smallest range holding every id. The wanted list is a run of rows
/// cut short at one end, so this is exactly its members.
fn contiguous_span(ids: &[u32]) -> Range<u32> {
    let low = ids.iter().copied().min();
    let high = ids.iter().copied().max();
    match (low, high) {
        (Some(low), Some(high)) => low..high + 1,
        _ => 0..0,
    }
}

#[cfg(test)]
#[path = "grid_places_tests.rs"]
mod placing_tests;
#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "grid_zoom_tests.rs"]
mod zoom_tests;
