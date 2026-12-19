//! Everything the grid decides, with no GPU or platform code.

use std::collections::HashMap;
use std::collections::HashSet;
use std::ops::Range;

use bytemuck::Pod;
use bytemuck::Zeroable;

use crate::atlas::AtlasShape;
use crate::atlas::Slot;
use crate::atlas::SlotAllocator;
use crate::layout::Layout;
use crate::layout::Spacing;

/// Slots kept beyond the wanted tiles. Decodes in flight never exceed it,
/// and the wanted tiles never exceed the rest, so every delivered tile finds
/// a slot.
pub const SPARE_SLOTS: u32 = 16;

pub const KIND_IMAGE: u32 = 0;
pub const KIND_LOADING: u32 = 1;
pub const KIND_FAILED: u32 = 2;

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
    slot_of: HashMap<u32, Slot>,
    slots: SlotAllocator,
    in_flight: HashSet<u32>,
    failed: HashSet<u32>,
    stats: GridStats,
    dirty: bool,
}

impl GridModel {
    #[must_use]
    pub fn new(shape: AtlasShape) -> Self {
        Self {
            shape,
            count: 0,
            folders: 0,
            bottom_inset: 0.0,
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
            slot_of: HashMap::with_capacity(shape.capacity() as usize),
            slots: SlotAllocator::new(shape),
            in_flight: HashSet::with_capacity(SPARE_SLOTS as usize),
            failed: HashSet::new(),
            stats: GridStats::default(),
            dirty: true,
        }
    }

    #[must_use]
    pub fn shape(&self) -> AtlasShape {
        self.shape
    }

    /// Starts over with `folders` folder tiles followed by `photos` photos;
    /// results still in flight are ignored.
    pub fn set_items(&mut self, folders: u32, photos: u32) {
        *self = Self {
            layout: self.layout.with_folders(folders),
            scale: self.scale,
            bottom_inset: self.bottom_inset,
            spacing: self.spacing,
            ..Self::new(self.shape)
        };
        self.folders = folders;
        self.count = folders.saturating_add(photos);
        self.refresh();
    }

    #[must_use]
    pub fn folders(&self) -> u32 {
        self.folders
    }

    /// Keeps `inset` logical pixels free below the last row, so it can scroll
    /// clear of a bar floating over the bottom of the grid.
    pub fn set_bottom_inset(&mut self, inset: f32) {
        self.bottom_inset = inset.max(0.0);
        self.layout = self.layout.with_bottom_inset(self.bottom_inset);
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.dirty = true;
        self.shown_rows = 0..0;
        self.refresh();
    }

    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn set_viewport(&mut self, width: f32, height: f32, scale: f32) {
        self.layout = self.layout_for(width, height);
        self.scale = scale.max(0.5);
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.shown_rows = 0..0;
        self.refresh();
    }

    /// How photo tiles sit in the grid. A fixed column count is capped at
    /// what the atlas can hold on screen at once.
    pub fn set_spacing(&mut self, spacing: Spacing) {
        self.spacing = spacing;
        self.layout = self.layout_for(self.layout.width, self.layout.height);
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.shown_rows = 0..0;
        self.dirty = true;
        self.refresh();
    }

    fn layout_for(&self, width: f32, height: f32) -> Layout {
        let pinnable = self.shape.capacity().saturating_sub(SPARE_SLOTS);
        let with = |columns: Option<u32>| {
            Layout::with_spacing(
                width,
                height,
                Spacing {
                    columns,
                    ..self.spacing
                },
            )
            .with_folders(self.folders)
            .with_bottom_inset(self.bottom_inset)
        };
        let fits = |layout: &Layout| layout.max_visible_with_folders() <= pinnable;
        match self.spacing.columns {
            None => with(None),
            Some(wanted) => (1..=wanted.max(1))
                .rev()
                .map(|columns| with(Some(columns)))
                .find(fits)
                .unwrap_or_else(|| with(Some(1))),
        }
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

    pub fn set_scroll(&mut self, scroll: f32) {
        let clamped = scroll.clamp(0.0, self.layout.max_scroll(self.count));
        if clamped != self.scroll {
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
        if finite != self.overscroll {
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
        self.keep = contiguous_span(&self.next_wanted);
        let skipped = self.wanted[self.cursor.min(self.wanted.len())..]
            .iter()
            .filter(|id| !self.keep.contains(id) && self.needs_load(**id))
            .count();
        self.stats.skipped_before_start += skipped as u64;
        std::mem::swap(&mut self.wanted, &mut self.next_wanted);
        self.cursor = 0;
    }

    fn needs_load(&self, id: u32) -> bool {
        !self.slot_of.contains_key(&id)
            && !self.failed.contains(&id)
            && !self.in_flight.contains(&id)
    }

    /// Frees the slot of the loaded tile furthest outside the wanted span.
    fn evict_one(&mut self) -> Option<Slot> {
        let distance = |id: u32| {
            if id < self.keep.start {
                self.keep.start - id
            } else {
                id.saturating_sub(self.keep.end.saturating_sub(1))
            }
        };
        let victim = self
            .slot_of
            .keys()
            .copied()
            .filter(|id| !self.keep.contains(id))
            .max_by_key(|id| distance(*id))?;
        self.stats.evicted += 1;
        self.slot_of.remove(&victim)
    }

    /// The next item the host should decode, best first. The host calls this
    /// while it has a free decoder and reports back with [`Self::deliver`] or
    /// [`Self::fail`].
    pub fn next_request(&mut self) -> Option<u32> {
        if self.in_flight.len() >= SPARE_SLOTS as usize {
            return None;
        }
        while let Some(&id) = self.wanted.get(self.cursor) {
            self.cursor += 1;
            if self.needs_load(id) {
                self.in_flight.insert(id);
                return Some(id);
            }
        }
        None
    }

    /// The host dropped every load it had started (it left the screen); the
    /// tiles they were for are asked for again, best first.
    pub fn cancel_requests(&mut self) {
        self.in_flight.clear();
        self.cursor = 0;
    }

    /// The pixels for `id` changed (its photo was edited); it is loaded again.
    pub fn reload(&mut self, id: u32) {
        if let Some(slot) = self.slot_of.remove(&id) {
            self.slots.give_back(slot);
        }
        self.failed.remove(&id);
        self.in_flight.remove(&id);
        self.cursor = 0;
        self.dirty = true;
    }

    /// A decoded tile for `id` arrived; returns the atlas slot to upload its
    /// pixels into, or `None` when it is no longer needed or nothing can be
    /// evicted to make room.
    pub fn deliver(&mut self, id: u32) -> Option<Slot> {
        self.in_flight.remove(&id);
        if !self.keep.contains(&id) || self.slot_of.contains_key(&id) {
            return None;
        }
        let slot = self.slots.take().or_else(|| self.evict_one())?;
        self.slot_of.insert(id, slot);
        self.stats.delivered += 1;
        if self.shown_items().contains(&id) {
            self.dirty = true;
        }
        self.slot_of.get(&id).copied()
    }

    /// Decoding `id` failed (no usable preview); it shows as failed.
    pub fn fail(&mut self, id: u32) {
        self.in_flight.remove(&id);
        if id < self.count && self.failed.insert(id) {
            self.dirty = true;
        }
    }

    /// Replaces `tiles` with the tiles on screen, ready for the renderer.
    /// The caller keeps `tiles` between frames, so drawing allocates nothing.
    pub fn fill_instances(&self, tiles: &mut Vec<TileInstance>) {
        let items = self
            .layout
            .items_in_rows(self.shown_rows.clone(), self.count);
        tiles.clear();
        tiles.extend(items.map(|id| {
            let (x, y) = self.layout.origin(id, self.count);
            let (width, height) = self.layout.size(id, self.count);
            let rect = [
                x * self.scale,
                (y - self.scroll - self.overscroll) * self.scale,
                width * self.scale,
                height * self.scale,
            ];
            let (kind, uv, layer) = match self.slot_of.get(&id) {
                Some(slot) => (KIND_IMAGE, self.uv(id, *slot), slot.layer),
                None if self.failed.contains(&id) => (KIND_FAILED, [0.0; 4], 0),
                None => (KIND_LOADING, [0.0; 4], 0),
            };
            TileInstance {
                rect,
                uv,
                layer,
                kind,
                selected: u32::from(self.selection == Some(id)),
                radius: self.radius(id) * self.scale,
            }
        }));
    }

    fn radius(&self, id: u32) -> f32 {
        if id < self.folders {
            crate::layout::FOLDER_RADIUS
        } else {
            self.layout.spacing.radius
        }
    }

    /// A folder fills only the top of its cell: see [`crate::layout::folder_pixels`].
    fn uv(&self, id: u32, slot: Slot) -> [f32; 4] {
        let [u0, v0, u1, v1] = self.shape.uv(slot);
        if id >= self.folders {
            return [u0, v0, u1, v1];
        }
        let side = self.shape.side() as f32;
        let (_, rows) = crate::layout::folder_pixels(self.shape.cell);
        [u0, v0, u1, v0 + (rows as f32 - 1.0) / side]
    }

    /// Selects the tile under a viewport point (logical pixels).
    pub fn click(&mut self, x: f32, y: f32) -> Option<u32> {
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

    /// True once after anything that changes the picture.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    #[must_use]
    pub fn stats(&self) -> GridStats {
        GridStats {
            loaded: self.slot_of.len(),
            in_flight: self.in_flight.len(),
            failed: self.failed.len(),
            used_bytes: self.slot_of.len() * self.shape.cell_bytes(),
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
#[path = "grid_tests.rs"]
mod tests;
