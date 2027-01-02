//! Large, uncropped photos for the biggest zoom, one to a texture layer.

use std::collections::HashMap;
use std::collections::HashSet;

use crate::atlas::without_cube;

const MIN_SIDE: u32 = 1280;
const MAX_SIDE: u32 = 2048;
const SIDE_STEP: u32 = 256;
const MEMORY: usize = 84 << 20;
const MIN_LAYERS: usize = 4;
const MAX_LAYERS: usize = 12;
const LOADS_AT_ONCE: usize = 2;

/// The square a whole photo has to fit in, and how many of them there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WholeShape {
    pub side: u32,
    pub layers: u32,
}

impl WholeShape {
    /// Sharp for a viewport `width` device pixels wide, within a fixed amount
    /// of memory.
    #[must_use]
    pub fn for_width(width: u32) -> Self {
        let side = width.clamp(MIN_SIDE, MAX_SIDE).next_multiple_of(SIDE_STEP);
        let layer = side as usize * side as usize * 4;
        let layers = (MEMORY / layer).clamp(MIN_LAYERS, MAX_LAYERS) as u32;
        Self {
            side,
            layers: without_cube(layers, layers),
        }
    }

    #[must_use]
    pub fn fits(&self, width: u32, height: u32) -> bool {
        (1..=self.side).contains(&width) && (1..=self.side).contains(&height)
    }
}

/// A photo in its layer's top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Whole {
    pub layer: u32,
    pub width: u32,
    pub height: u32,
    /// Not a quick stand-in.
    is_sharp: bool,
}

#[derive(Debug)]
pub(crate) struct Wholes {
    shape: WholeShape,
    held: HashMap<u32, Whole>,
    free: Vec<u32>,
    /// Best first, never more than there are layers.
    wanted: Vec<u32>,
    in_flight: HashSet<u32>,
    /// Started, but now waiting for a download or a retry.
    waiting: HashSet<u32>,
    failed: HashSet<u32>,
}

impl Wholes {
    pub(crate) fn new(shape: WholeShape) -> Self {
        Self {
            shape,
            held: HashMap::new(),
            free: (0..shape.layers).rev().collect(),
            wanted: Vec::with_capacity(MAX_LAYERS),
            in_flight: HashSet::new(),
            waiting: HashSet::new(),
            failed: HashSet::new(),
        }
    }

    pub(crate) fn shape(&self) -> WholeShape {
        self.shape
    }

    pub(crate) fn get(&self, id: u32) -> Option<Whole> {
        self.held.get(&id).copied()
    }

    /// Wants these photos and no others; what is held stays until its layer
    /// is needed.
    pub(crate) fn want(&mut self, ids: impl Iterator<Item = u32>) {
        self.wanted.clear();
        self.wanted.extend(ids.take(self.shape.layers as usize));
        self.failed.retain(|id| self.wanted.contains(id));
    }

    pub(crate) fn next_request(&mut self) -> Option<u32> {
        if self.in_flight.len() >= LOADS_AT_ONCE {
            return None;
        }
        let id = self
            .wanted
            .iter()
            .copied()
            .find(|id| self.needs_load(*id))?;
        self.in_flight.insert(id);
        Some(id)
    }

    fn needs_load(&self, id: u32) -> bool {
        !self.in_flight.contains(&id)
            && !self.waiting.contains(&id)
            && !self.failed.contains(&id)
            && !self.held.get(&id).is_some_and(|whole| whole.is_sharp)
    }

    pub(crate) fn next_dropped(&mut self) -> Option<u32> {
        let id = [&self.in_flight, &self.waiting]
            .into_iter()
            .flatten()
            .copied()
            .find(|id| !self.wanted.contains(id))?;
        self.finish(id);
        Some(id)
    }

    /// The load takes long and leaves its place to the next photo.
    pub(crate) fn wait(&mut self, id: u32) {
        if self.in_flight.remove(&id) {
            self.waiting.insert(id);
        }
    }

    fn finish(&mut self, id: u32) {
        self.in_flight.remove(&id);
        self.waiting.remove(&id);
    }

    pub(crate) fn cancel_requests(&mut self) {
        self.in_flight.clear();
        self.waiting.clear();
    }

    pub(crate) fn deliver(
        &mut self,
        id: u32,
        width: u32,
        height: u32,
        is_sharp: bool,
    ) -> Option<Whole> {
        let is_wanted = self.wanted.contains(&id) && self.improves(id, width, is_sharp);
        if is_sharp {
            self.finish(id);
        }
        if !is_wanted || !self.shape.fits(width, height) {
            return None;
        }
        let layer = match self.held.get(&id) {
            Some(whole) => whole.layer,
            None => self.free.pop().or_else(|| self.evict_one())?,
        };
        let whole = Whole {
            layer,
            width,
            height,
            is_sharp,
        };
        self.held.insert(id, whole);
        Some(whole)
    }

    fn improves(&self, id: u32, width: u32, is_sharp: bool) -> bool {
        self.held
            .get(&id)
            .is_none_or(|whole| !whole.is_sharp && (is_sharp || width > whole.width))
    }

    fn evict_one(&mut self) -> Option<u32> {
        let middle = self.wanted.first().copied()?;
        let victim = self
            .held
            .keys()
            .copied()
            .filter(|id| !self.wanted.contains(id))
            .max_by_key(|id| id.abs_diff(middle))?;
        self.held.remove(&victim).map(|whole| whole.layer)
    }

    pub(crate) fn fail(&mut self, id: u32) {
        self.finish(id);
        self.failed.insert(id);
    }

    /// The photo held becomes a stand-in for a newer one.
    pub(crate) fn reload(&mut self, id: u32) {
        if let Some(whole) = self.held.get_mut(&id) {
            whole.is_sharp = false;
        }
        self.finish(id);
        self.failed.remove(&id);
    }

    /// Every photo held becomes a stand-in for a newer one.
    pub(crate) fn recheck(&mut self) {
        self.held
            .values_mut()
            .for_each(|whole| whole.is_sharp = false);
        self.failed.clear();
    }

    /// Follows photos to their new places in a listing; what was being loaded
    /// is asked for again.
    pub(crate) fn moved(self, places: &HashMap<u32, u32>) -> Self {
        let held: HashMap<u32, Whole> = self
            .held
            .iter()
            .filter_map(|(id, whole)| places.get(id).map(|new| (*new, *whole)))
            .collect();
        let free = (0..self.shape.layers)
            .rev()
            .filter(|layer| held.values().all(|whole| whole.layer != *layer))
            .collect();
        Self {
            held,
            free,
            ..Self::new(self.shape)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: WholeShape = WholeShape { side: 8, layers: 2 };

    #[test]
    fn layers_fit_the_memory_at_every_width() {
        assert_eq!(
            WholeShape::for_width(1179),
            WholeShape {
                side: 1280,
                layers: 11
            }
        );
        assert_eq!(
            WholeShape::for_width(5000),
            WholeShape {
                side: 2048,
                layers: 5
            }
        );
        assert!((1..5000).all(|width| WholeShape::for_width(width).layers % 6 != 0));
    }

    #[test]
    fn a_stand_in_gives_way_to_the_sharp_photo_in_the_same_layer() {
        let mut wholes = Wholes::new(SHAPE);
        wholes.want([4].into_iter());
        assert_eq!(wholes.next_request(), Some(4));
        let quick = wholes.deliver(4, 3, 2, false).unwrap();
        assert_eq!(wholes.next_request(), None, "its load goes on");
        let sharp = wholes.deliver(4, 6, 4, true).unwrap();
        assert_eq!(sharp.layer, quick.layer);
        assert_eq!(wholes.deliver(4, 3, 2, false), None);
        assert_eq!(wholes.next_request(), None);
    }

    #[test]
    fn a_rechecked_photo_is_held_and_asked_for_again() {
        let mut wholes = Wholes::new(WholeShape::for_width(8));
        wholes.want([4].into_iter());
        assert_eq!(wholes.next_request(), Some(4));
        let whole = wholes.deliver(4, 6, 4, true).unwrap();
        assert_eq!(wholes.next_request(), None);
        wholes.recheck();
        assert_eq!(wholes.next_request(), Some(4));
        assert_eq!(wholes.get(4).unwrap().layer, whole.layer);
        assert!(wholes.deliver(4, 6, 4, true).is_some());
    }

    #[test]
    fn a_wanted_photo_takes_the_layer_of_the_furthest_other() {
        let mut wholes = Wholes::new(SHAPE);
        wholes.want([1, 9].into_iter());
        let one = wholes.deliver(1, 8, 8, true).unwrap();
        wholes.deliver(9, 8, 8, true).unwrap();
        wholes.want([10, 9].into_iter());
        assert_eq!(wholes.deliver(10, 8, 8, true).unwrap().layer, one.layer);
        assert_eq!(wholes.get(1), None);
        assert!(wholes.get(9).is_some());
    }

    #[test]
    fn refuses_unwanted_and_oversized_photos() {
        let mut wholes = Wholes::new(SHAPE);
        wholes.want([1].into_iter());
        assert_eq!(wholes.deliver(2, 8, 8, true), None);
        assert_eq!(wholes.deliver(1, 9, 8, true), None);
        assert_eq!(wholes.deliver(1, 0, 8, true), None);
    }

    #[test]
    fn a_dropped_or_failed_load_can_be_asked_for_again() {
        let mut wholes = Wholes::new(SHAPE);
        wholes.want([1, 2].into_iter());
        assert_eq!(wholes.next_request(), Some(1));
        assert_eq!(wholes.next_request(), Some(2));
        wholes.fail(2);
        assert_eq!(wholes.next_request(), None);
        wholes.want([3].into_iter());
        assert_eq!(wholes.next_dropped(), Some(1));
        assert_eq!(wholes.next_dropped(), None);
        wholes.want([2].into_iter());
        assert_eq!(wholes.next_request(), Some(2));
    }

    #[test]
    fn a_slow_load_leaves_its_place_and_can_still_arrive_or_be_dropped() {
        let mut wholes = Wholes::new(WholeShape { side: 8, layers: 4 });
        wholes.want([1, 2, 3].into_iter());
        assert_eq!(wholes.next_request(), Some(1));
        assert_eq!(wholes.next_request(), Some(2));
        assert_eq!(wholes.next_request(), None);
        wholes.wait(1);
        wholes.wait(2);
        assert_eq!(wholes.next_request(), Some(3));
        assert_eq!(wholes.next_request(), None, "nothing is asked for twice");
        assert!(wholes.deliver(1, 8, 8, true).is_some());
        wholes.want([1, 3].into_iter());
        assert_eq!(wholes.next_dropped(), Some(2));
        assert_eq!(wholes.next_dropped(), None);
    }

    #[test]
    fn a_new_listing_keeps_the_photos_that_stay() {
        let mut wholes = Wholes::new(SHAPE);
        wholes.want([0, 1].into_iter());
        wholes.deliver(0, 8, 8, true).unwrap();
        let kept = wholes.deliver(1, 8, 4, true).unwrap();
        let mut wholes = wholes.moved(&HashMap::from([(1, 5)]));
        assert_eq!(wholes.get(5), Some(kept));
        wholes.want([6].into_iter());
        assert_ne!(wholes.deliver(6, 8, 8, true).unwrap().layer, kept.layer);
    }
}
