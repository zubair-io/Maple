//! Everything the grid decides, with no GPU or platform code.

use std::collections::HashMap;
use std::collections::HashSet;
use std::ops::Range;

use bytemuck::Pod;
use bytemuck::Zeroable;
use maple_browse::budget::DecodedBudget;
use maple_browse::budget::ViewId;
use maple_browse::wanted::WantedQueue;

use crate::atlas::AtlasShape;
use crate::atlas::Slot;
use crate::atlas::SlotAllocator;
use crate::layout::Layout;

const GRID_VIEW: ViewId = ViewId(1);
/// Slots the budget leaves free. Decodes in flight never exceed it, and pins
/// never exceed the rest, so every delivered tile finds a slot.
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
    pub padding: u32,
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
    Layout::new(width, height).max_visible() + SPARE_SLOTS
}

pub struct GridModel {
    shape: AtlasShape,
    count: u32,
    layout: Layout,
    scale: f32,
    scroll: f32,
    selection: Option<u32>,
    shown_rows: Range<u32>,
    queue: WantedQueue<u32>,
    budget: DecodedBudget<u32, ()>,
    slot_of: HashMap<u32, Slot>,
    wanted: Vec<u32>,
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
            layout: Layout::new(1.0, 1.0),
            scale: 1.0,
            scroll: 0.0,
            selection: None,
            shown_rows: 0..0,
            queue: WantedQueue::new(),
            budget: DecodedBudget::new(
                shape.capacity().saturating_sub(SPARE_SLOTS) as usize * shape.cell_bytes(),
            ),
            slot_of: HashMap::new(),
            wanted: Vec::new(),
            slots: SlotAllocator::new(shape),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            stats: GridStats::default(),
            dirty: true,
        }
    }

    #[must_use]
    pub fn shape(&self) -> AtlasShape {
        self.shape
    }

    /// Starts over with `count` items; results still in flight are ignored.
    pub fn set_count(&mut self, count: u32) {
        *self = Self {
            layout: self.layout,
            scale: self.scale,
            ..Self::new(self.shape)
        };
        self.count = count;
        self.refresh();
    }

    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn set_viewport(&mut self, width: f32, height: f32, scale: f32) {
        self.layout = Layout::new(width, height);
        self.scale = scale.max(0.5);
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.shown_rows = 0..0;
        self.refresh();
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

    /// Recomputes what to load and what to keep when the shown rows change:
    /// on-screen first, then a page ahead, then a page behind, nearest first.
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
        self.wanted.clear();
        self.wanted.extend(wanted);
        let missing = self
            .wanted
            .iter()
            .copied()
            .filter(|id| self.needs_load(*id))
            .collect::<Vec<_>>();
        self.stats.skipped_before_start += self.queue.set_wanted(missing) as u64;
        self.queue.forget_unwanted();
        let evicted = self.budget.set_pins(GRID_VIEW, self.wanted.iter().copied());
        self.release(evicted);
    }

    fn needs_load(&self, id: u32) -> bool {
        !self.slot_of.contains_key(&id)
            && !self.failed.contains(&id)
            && !self.in_flight.contains(&id)
    }

    /// Gives the atlas slots of evicted tiles back and lets them load again.
    fn release(&mut self, evicted: Vec<u32>) {
        for key in evicted {
            if let Some(slot) = self.slot_of.remove(&key) {
                self.slots.give_back(slot);
            }
            self.queue.forget(&key);
            self.stats.evicted += 1;
        }
    }

    /// The next item the host should decode, best first. The host calls this
    /// while it has a free decoder and reports back with [`Self::deliver`] or
    /// [`Self::fail`].
    pub fn next_request(&mut self) -> Option<u32> {
        if self.in_flight.len() >= SPARE_SLOTS as usize {
            return None;
        }
        while let Some(id) = self.queue.start_next() {
            if self.needs_load(id) {
                self.in_flight.insert(id);
                return Some(id);
            }
        }
        None
    }

    /// A decoded tile for `id` arrived; returns the atlas slot to upload its
    /// pixels into, or `None` when it is no longer needed or nothing can be
    /// evicted to make room.
    pub fn deliver(&mut self, id: u32) -> Option<Slot> {
        self.in_flight.remove(&id);
        if id >= self.count || self.slot_of.contains_key(&id) {
            return None;
        }
        let Some(slot) = self.slots.take() else {
            self.queue.forget(&id);
            return None;
        };
        self.slot_of.insert(id, slot);
        let evicted = self.budget.insert(id, (), self.shape.cell_bytes());
        self.release(evicted);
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
            let (x, y) = self.layout.origin(id);
            let tile = self.layout.tile;
            let rect = [
                x * self.scale,
                (y - self.scroll) * self.scale,
                tile * self.scale,
                tile * self.scale,
            ];
            let (kind, uv, layer) = match self.slot_of.get(&id) {
                Some(slot) => (KIND_IMAGE, self.shape.uv(*slot), slot.layer),
                None if self.failed.contains(&id) => (KIND_FAILED, [0.0; 4], 0),
                None => (KIND_LOADING, [0.0; 4], 0),
            };
            TileInstance {
                rect,
                uv,
                layer,
                kind,
                selected: u32::from(self.selection == Some(id)),
                padding: 0,
            }
        }));
    }

    /// Selects the tile under a viewport point (logical pixels).
    pub fn click(&mut self, x: f32, y: f32) -> Option<u32> {
        let hit = self.layout.hit(x, y + self.scroll, self.count);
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
        let current = self.selection.unwrap_or(0) as i64;
        let step = i64::from(rows) * i64::from(self.layout.columns) + i64::from(columns);
        let next = (current + if self.selection.is_some() { step } else { 0 })
            .clamp(0, i64::from(self.count) - 1) as u32;
        self.selection = Some(next);
        self.dirty = true;
        let (_, top) = self.layout.origin(next);
        let bottom = top + self.layout.tile;
        let margin = crate::layout::PADDING;
        if top - margin < self.scroll {
            self.set_scroll(top - margin);
        } else if bottom + margin > self.scroll + self.layout.height {
            self.set_scroll(bottom + margin - self.layout.height);
        }
        Some(next)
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
            used_bytes: self.budget.used_bytes(),
            ..self.stats
        }
    }

    #[must_use]
    pub fn shown_items(&self) -> Range<u32> {
        self.layout
            .items_in_rows(self.shown_rows.clone(), self.count)
    }
}

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;
