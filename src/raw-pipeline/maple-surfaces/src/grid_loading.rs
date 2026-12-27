//! Which tiles are asked for, waited on, drawn and dropped.

use std::collections::HashMap;
use std::collections::HashSet;

use super::GridModel;
use super::SPARE_SLOTS;
use crate::atlas::Slot;

impl GridModel {
    /// Lists the items anew where the reader is. `previous` holds, for each
    /// new item, the index it had before, or a negative number for a new one;
    /// an item that was there keeps its tile, its load and the selection.
    pub fn keep_items(&mut self, folders: u32, photos: u32, previous: &[i32]) {
        let mut before = std::mem::replace(self, Self::new(self.shape));
        self.set_from(&before, folders, photos);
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
        for (id, slot) in before.slot_of.drain() {
            match moved.get(&id) {
                Some(new) => {
                    self.slot_of.insert(*new, slot);
                }
                None => self.slots.give_back(slot),
            }
        }
        self.stats = before.stats;
        self.scroll = before.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.overscroll = before.overscroll;
        self.shown_rows = 0..0;
        self.refresh();
    }

    pub(super) fn needs_load(&self, id: u32) -> bool {
        !self.has_final(id)
            && !self.failed.contains(&id)
            && !self.in_flight.contains(&id)
            && !self.waiting.contains(&id)
    }

    fn has_final(&self, id: u32) -> bool {
        self.slot_of.contains_key(&id) && !self.previews.contains(&id)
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
        self.previews.remove(&victim);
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
    }

    /// The pixels for `id` changed (its photo was edited); it is loaded again.
    pub fn reload(&mut self, id: u32) {
        if let Some(slot) = self.slot_of.remove(&id) {
            self.slots.give_back(slot);
        }
        self.previews.remove(&id);
        self.failed.remove(&id);
        self.in_flight.remove(&id);
        self.waiting.remove(&id);
        self.cursor = 0;
        self.dirty = true;
    }

    /// A decoded tile for `id` arrived; returns the atlas slot to upload its
    /// pixels into, or `None` when it is no longer needed or nothing can be
    /// evicted to make room.
    pub fn deliver(&mut self, id: u32) -> Option<Slot> {
        self.in_flight.remove(&id);
        self.waiting.remove(&id);
        if self.has_final(id) {
            return None;
        }
        let slot = self.place(id)?;
        self.previews.remove(&id);
        self.failed.remove(&id);
        self.stats.delivered += 1;
        Some(slot)
    }

    /// A quick stand-in for `id` arrived ahead of its sharp tile, whose load
    /// goes on. Returns the slot to upload it into, or `None` when it is no
    /// longer needed.
    pub fn deliver_preview(&mut self, id: u32) -> Option<Slot> {
        if self.has_final(id) {
            return None;
        }
        let slot = self.place(id)?;
        self.previews.insert(id);
        Some(slot)
    }

    /// The slot of a wanted tile: the one it has, else a free one.
    fn place(&mut self, id: u32) -> Option<Slot> {
        if !self.keep.contains(&id) {
            return None;
        }
        let slot = match self.slot_of.get(&id) {
            Some(slot) => *slot,
            None => self.slots.take().or_else(|| self.evict_one())?,
        };
        self.slot_of.insert(id, slot);
        if self.shown_items().contains(&id) {
            self.dirty = true;
        }
        Some(slot)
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
}
