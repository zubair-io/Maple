//! Photos where the host put them, what it shows on them, and where they are.

use std::sync::Arc;

use super::GridModel;
use crate::marks::Mark;
use crate::marks::TileLook;
use crate::marks::MOST_MARKS;
use crate::places::Places;
use crate::zoom::Rect;

/// A photo on screen, its height, and how far its top is below the viewport's.
#[derive(Debug, Clone, Copy)]
pub(super) struct Held {
    id: u32,
    top: f32,
    height: f32,
    /// The scroll offset that held it there.
    scroll: f32,
}

impl Held {
    /// Whether the reader scrolled; a host's scroller may round the offset.
    pub(super) fn is_left_at(&self, scroll: f32) -> bool {
        (scroll - self.scroll).abs() >= 1.0
    }
}

impl GridModel {
    /// Lists the photos anew and where they go. `previous` is as in
    /// [`Self::keep_items`]; leave it empty for another folder, which starts
    /// at the top. The photos on screen stay where they are; the host is told
    /// through [`Self::take_moved`] when that takes a new scroll offset.
    pub fn arrange(&mut self, places: Places, previous: &[i32]) {
        let held = self.held(|id| {
            let new = previous.iter().position(|old| *old == id as i32)?;
            u32::try_from(new).ok()
        });
        let count = places.count();
        self.places = Some(Arc::new(places));
        if previous.iter().any(|old| *old >= 0) {
            self.keep_items(0, count, previous);
            self.hold(held);
        } else {
            self.set_items(0, count);
            self.moved = true;
        }
    }

    /// Puts the same photos in other places, such as after a resize.
    pub fn set_places(&mut self, places: Places) {
        if places.count() != self.count {
            return;
        }
        let held = self.held(Some);
        self.places = Some(Arc::new(places));
        self.relevel(self.layout.width, self.layout.height);
        self.zoom.stop();
        self.start_over_rows();
        self.hold(held);
    }

    /// Room above the photos for what the host scrolls with them. The photos
    /// on screen stay where they are.
    pub fn set_head(&mut self, head: f32) {
        let head = if head.is_finite() { head.max(0.0) } else { 0.0 };
        if head == self.head {
            return;
        }
        let held = self.held(Some);
        self.head = head;
        self.layout.head = head;
        self.start_over_rows();
        self.hold(held);
    }

    fn start_over_rows(&mut self) {
        self.scroll = self.scroll.clamp(0.0, self.layout.max_scroll(self.count));
        self.shown_rows = 0..0;
        self.moved = true;
        self.dirty = true;
        self.refresh();
    }

    /// The photo already held, or else the topmost on screen, that `place`
    /// still has an id for; none while the grid is at its top, where it stays.
    pub(super) fn held(&self, place: impl Fn(u32) -> Option<u32>) -> Option<Held> {
        if let Some(held) = self.held {
            if let Some(id) = place(held.id) {
                return Some(Held { id, ..held });
            }
        }
        if self.scroll <= 0.0 || self.zoom.is_pinching() {
            return None;
        }
        self.shown_items()
            .filter(|id| {
                let bottom =
                    self.layout.origin(*id, self.count).1 + self.layout.size(*id, self.count).1;
                bottom > self.scroll
            })
            .find_map(|id| {
                Some(Held {
                    id: place(id)?,
                    top: self.layout.origin(id, self.count).1 - self.scroll,
                    height: self.layout.size(id, self.count).1,
                    scroll: self.scroll,
                })
            })
    }

    /// Scrolls a photo back to where it was; one cut off at the top stays cut
    /// at the same place in its picture.
    pub(super) fn hold(&mut self, held: Option<Held>) {
        self.held = None;
        let Some(held) = held.filter(|held| held.id < self.count) else {
            return;
        };
        let top = self.layout.origin(held.id, self.count).1;
        let grown = if held.top < 0.0 {
            self.layout.size(held.id, self.count).1 / held.height
        } else {
            1.0
        };
        let scroll = (top - held.top * grown).clamp(0.0, self.layout.max_scroll(self.count));
        self.held = Some(Held { scroll, ..held });
        self.moved = true;
        if scroll != self.scroll {
            self.scroll = scroll;
            self.start_over_rows();
        }
    }

    /// What the host shows on a photo's tile.
    pub fn set_look(&mut self, id: u32, look: TileLook) {
        if id >= self.count || self.look(id) == look {
            return;
        }
        if look == TileLook::PLAIN {
            self.looks.remove(&id);
        } else {
            self.looks.insert(id, look);
        }
        self.dirty = true;
    }

    /// How far, in points, a checked photo draws back from its outline.
    pub fn set_frame_inset(&mut self, inset: f32) {
        self.frame_inset = inset.max(0.0);
        self.dirty = true;
    }

    pub(super) fn look(&self, id: u32) -> TileLook {
        self.looks.get(&id).copied().unwrap_or(TileLook::PLAIN)
    }

    /// The size of mark `number`, whose picture the host uploads next.
    /// Returns false when there is no such number or it is too large.
    pub fn set_mark(&mut self, number: u32, mark: Mark) -> bool {
        if !(1..=MOST_MARKS).contains(&number) || !mark.fits() {
            return false;
        }
        self.marks[number as usize - 1] = Some(mark);
        self.dirty = true;
        true
    }

    /// The item at a viewport point, where it rests; none while fingers
    /// pinch the grid.
    #[must_use]
    pub fn hit(&self, x: f32, y: f32) -> Option<u32> {
        if self.zoom.is_pinching() {
            return None;
        }
        self.layout
            .hit(x, y + self.scroll + self.overscroll, self.count)
    }

    /// Where an item rests, in points from the top left of the grid's
    /// content.
    #[must_use]
    pub fn rect(&self, id: u32) -> Option<Rect> {
        (id < self.count).then(|| {
            let (x, y) = self.layout.origin(id, self.count);
            let (width, height) = self.layout.size(id, self.count);
            Rect {
                x,
                y,
                width,
                height,
            }
        })
    }

    /// Items on screen whose sharp tile has neither arrived nor failed.
    #[must_use]
    pub fn missing(&self) -> u32 {
        let is_missing = |id: &u32| !self.has_final(*id) && !self.failed.contains(id);
        self.shown_items().filter(is_missing).count() as u32
    }

    /// Whether the photos are where the host put them, with its headings
    /// between them, or about to be.
    #[must_use]
    pub fn is_placed(&self) -> bool {
        self.layout.is_placed() && !self.is_zooming()
    }
}
