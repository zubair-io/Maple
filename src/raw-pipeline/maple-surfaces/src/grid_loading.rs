//! Which tiles are asked for, waited on, drawn and dropped.

use std::collections::HashMap;
use std::collections::HashSet;

use super::GridModel;
use super::SPARE_SLOTS;
use crate::atlas::AtlasShape;
use crate::atlas::Slot;
use crate::atlas::Tile;
use crate::wholes::Whole;

impl GridModel {
    /// Lists the items anew where the reader is. `previous` holds, for each
    /// new item, the index it had before, or a negative number for a new one;
    /// an item that was there keeps its tile, its load and the selection.
    pub fn keep_items(&mut self, folders: u32, photos: u32, previous: &[i32]) {
        let mut before = std::mem::replace(self, Self::new(self.shape));
        let was_zooming = before.is_zooming();
        self.set_from(&mut before, folders, photos);
        self.aspects = self.moved_aspects(&before, previous);
        self.relevel(before.layout.width, before.layout.height);
        if self.layout.columns == before.layout.columns {
            self.layout.skip = before.layout.skip;
        }
        let moved: HashMap<u32, u32> = previous
            .iter()
            .zip(0..self.count)
            .filter_map(|(old, new)| u32::try_from(*old).ok().map(|old| (old, new)))
            .collect();
        let remap = |ids: &HashSet<u32>| -> HashSet<u32> {
            ids.iter().filter_map(|id| moved.get(id).copied()).collect()
        };
        self.previews = remap(&before.previews);
        self.in_flight = remap(&before.in_flight);
        self.waiting = remap(&before.waiting);
        self.failed = remap(&before.failed);
        self.selection = before.selection.and_then(|id| moved.get(&id).copied());
        self.slots = before.slots;
        for (id, tile) in before.tile_of.drain() {
            match moved.get(&id) {
                Some(new) => {
                    self.tile_of.insert(*new, tile);
                }
                None => self.slots.give_back(tile.slot),
            }
        }
        self.looks = before
            .looks
            .iter()
            .filter_map(|(id, look)| moved.get(id).map(|new| (*new, *look)))
            .collect();
        let pinched = moved
            .get(&(before.folders + before.zoom.photo))
            .and_then(|id| id.checked_sub(self.folders));
        if let (true, Some(photo)) = (was_zooming, pinched) {
            self.zoom = before.zoom;
            self.zoom.photo = photo;
        }
        self.wholes = before.wholes.moved(&moved);
        self.stats = before.stats;
        self.scroll = before.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.overscroll = before.overscroll;
        self.shown_rows = 0..0;
        self.refresh();
    }

    fn moved_aspects(&self, before: &Self, previous: &[i32]) -> Vec<f32> {
        let known = |old: i32| {
            let photo = u32::try_from(old).ok()?.checked_sub(before.folders)?;
            before.aspects.get(photo as usize).copied()
        };
        (self.folders..self.count)
            .map(|id| {
                previous
                    .get(id as usize)
                    .copied()
                    .and_then(known)
                    .unwrap_or(0.0)
            })
            .collect()
    }

    pub(super) fn needs_load(&self, id: u32) -> bool {
        !self.has_final(id)
            && !self.failed.contains(&id)
            && !self.in_flight.contains(&id)
            && !self.waiting.contains(&id)
    }

    pub(super) fn has_final(&self, id: u32) -> bool {
        self.tile_of.contains_key(&id) && !self.previews.contains(&id)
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
            .tile_of
            .keys()
            .copied()
            .filter(|id| !self.keep.contains(id))
            .max_by_key(|id| distance(*id))?;
        self.stats.evicted += 1;
        self.previews.remove(&victim);
        self.tile_of.remove(&victim).map(|tile| tile.slot)
    }

    /// Adds layers to the atlas when more photos are on screen than it holds,
    /// as rows of narrow ones can be; [`super::slots_needed`] counts equal
    /// columns. Call before [`Self::next_request`], and hand the shape to the
    /// renderer's `grow` before the next upload.
    pub fn grow(&mut self, max_layers: u32) -> Option<AtlasShape> {
        if self.zoom.is_pinching() {
            return None;
        }
        let needed = self.shown_items().len() as u32 + SPARE_SLOTS;
        if needed <= self.shape.capacity() {
            return None;
        }
        let shape = self.shape.grown(needed, max_layers)?;
        self.slots.grow(shape, self.shape.layers);
        self.shape = shape;
        self.shown_rows = 0..0;
        self.refresh();
        Some(shape)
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

    /// The load for `id` is waiting for a download or a retry, and leaves its
    /// place to the next tile. It still ends in [`Self::deliver`] or
    /// [`Self::fail`].
    pub fn wait(&mut self, id: u32) {
        if self.in_flight.remove(&id) {
            self.waiting.insert(id);
        }
    }

    /// A tile whose load, or whose retries after a failure, the reader has
    /// scrolled away from. The host stops that work; the tile is asked for
    /// again when it is wanted again. Call it until it returns `None`, before
    /// asking for requests.
    pub fn next_dropped(&mut self) -> Option<u32> {
        let id = [&self.in_flight, &self.waiting, &self.failed]
            .into_iter()
            .flatten()
            .copied()
            .find(|id| !self.keep.contains(id))?;
        self.in_flight.remove(&id);
        self.waiting.remove(&id);
        self.failed.remove(&id);
        Some(id)
    }

    /// The host dropped every load it had started (it left the screen); the
    /// tiles they were for are asked for again, best first.
    pub fn cancel_requests(&mut self) {
        self.in_flight.clear();
        self.waiting.clear();
        self.cursor = 0;
        self.wholes.cancel_requests();
    }

    /// The pixels for `id` changed (its photo was edited); it is loaded again.
    pub fn reload(&mut self, id: u32) {
        if let Some(tile) = self.tile_of.remove(&id) {
            self.slots.give_back(tile.slot);
        }
        self.previews.remove(&id);
        self.failed.remove(&id);
        self.in_flight.remove(&id);
        self.waiting.remove(&id);
        self.wholes.forget(id);
        self.cursor = 0;
        self.dirty = true;
    }

    /// The files behind the photos may have changed while nobody looked; each
    /// is loaded again when it is wanted, and keeps its picture until then.
    pub fn recheck(&mut self) {
        self.previews.extend(self.tile_of.keys());
        self.failed.clear();
        self.wholes.recheck();
        self.cursor = 0;
    }

    /// A decoded tile for `id` arrived; returns the atlas slot to upload its
    /// pixels into, or `None` when it is no longer needed or nothing can be
    /// evicted to make room.
    pub fn deliver(&mut self, id: u32) -> Option<Slot> {
        let (width, height) = (self.shape.cell, self.shape.cell_height);
        self.deliver_photo(id, width, height, true)
            .map(|tile| tile.slot)
    }

    /// A whole photo of `width` × `height` pixels for `id` arrived: the sharp
    /// one, or a quick stand-in ahead of it. Returns where to upload it, or
    /// `None` when it is no longer needed or larger than a cell.
    pub fn deliver_photo(
        &mut self,
        id: u32,
        width: u32,
        height: u32,
        is_sharp: bool,
    ) -> Option<Tile> {
        if is_sharp {
            self.in_flight.remove(&id);
            self.waiting.remove(&id);
        }
        if self.has_final(id) || !self.shape.fits(width, height) {
            return None;
        }
        let tile = self.place(id, width, height)?;
        if is_sharp {
            self.previews.remove(&id);
            self.failed.remove(&id);
            self.stats.delivered += 1;
        } else {
            self.previews.insert(id);
        }
        Some(tile)
    }

    /// A quick stand-in for `id` arrived ahead of its sharp tile, whose load
    /// goes on. Returns the slot to upload it into, or `None` when it is no
    /// longer needed.
    pub fn deliver_preview(&mut self, id: u32) -> Option<Slot> {
        let (width, height) = (self.shape.cell, self.shape.cell_height);
        self.deliver_photo(id, width, height, false)
            .map(|tile| tile.slot)
    }

    /// Puts a wanted tile in the slot it has, else in a free one.
    fn place(&mut self, id: u32, width: u32, height: u32) -> Option<Tile> {
        if !self.keep.contains(&id) {
            return None;
        }
        let slot = match self.tile_of.get(&id) {
            Some(tile) => tile.slot,
            None => self.slots.take().or_else(|| self.evict_one())?,
        };
        let tile = Tile {
            slot,
            width,
            height,
        };
        self.tile_of.insert(id, tile);
        if self.is_zooming() || self.shown_items().contains(&id) {
            self.dirty = true;
        }
        Some(tile)
    }

    /// Decoding `id` failed; it shows as failed, or keeps its stand-in, until
    /// a later [`Self::deliver`] or until it is scrolled away.
    pub fn fail(&mut self, id: u32) {
        self.in_flight.remove(&id);
        self.waiting.remove(&id);
        if id < self.count && self.failed.insert(id) {
            self.dirty = true;
        }
    }

    /// The next photo to load whole and large, for the biggest zoom. Handled
    /// like [`Self::next_request`], and reported to [`Self::deliver_whole`]
    /// or [`Self::fail_whole`].
    pub fn next_whole_request(&mut self) -> Option<u32> {
        self.wholes.next_request()
    }

    /// A whole photo nobody waits for any more; its load can stop.
    pub fn next_whole_dropped(&mut self) -> Option<u32> {
        self.wholes.next_dropped()
    }

    /// A whole photo of `width` × `height` pixels arrived, or a quick stand-in
    /// for it while its load goes on. Returns where to upload it, or `None`
    /// when it is not needed or larger than [`Self::whole_shape`].
    pub fn deliver_whole(
        &mut self,
        id: u32,
        width: u32,
        height: u32,
        is_sharp: bool,
    ) -> Option<Whole> {
        let whole = self.wholes.deliver(id, width, height, is_sharp)?;
        self.dirty = true;
        Some(whole)
    }

    /// The load for `id` waits for a download or a retry and leaves its place
    /// to the next photo.
    pub fn wait_whole(&mut self, id: u32) {
        self.wholes.wait(id);
    }

    pub fn fail_whole(&mut self, id: u32) {
        self.wholes.fail(id);
    }
}
