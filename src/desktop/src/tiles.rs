//! The grid's tile state on `maple-browse`: what the view wants this frame, what is decoded, and what failed.
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::{Arc, Mutex, PoisonError},
};

use gpui::RenderImage;
use maple_browse::{
    budget::{DecodedBudget, ViewId},
    loader::Loader,
    thumb_pack::{PackLimits, ThumbPack},
};

use crate::{hot_tier, library::Photo, pixels::Pixels};

const DECODED_BUDGET_BYTES: usize = 256 << 20;
const GRID: ViewId = ViewId(1);

pub enum Tile<'a> {
    Ready(&'a Pixels),
    Failed,
    Pending,
}

type Job = Box<dyn Fn(&usize) -> Option<Pixels> + Send + Sync>;
type Notify = Box<dyn Fn() + Send + Sync>;

pub struct Tiles {
    loader: Loader<usize, Pixels, Job, Notify>,
    budget: DecodedBudget<usize, Pixels>,
    pack: Option<Arc<Mutex<ThumbPack>>>,
    /// The budget drops evicted values; the window still has to free their GPU copies.
    images: HashMap<usize, Arc<RenderImage>>,
    failed: HashSet<usize>,
    /// Shown tiles whose photo changed: they stay up until their replacement arrives.
    stale: HashSet<usize>,
    /// The grid positions and the filter order last asked for.
    wanted: Option<(Range<usize>, Arc<[usize]>)>,
    produced: usize,
}

/// Indices in `visible`, then the page after it, then the page before it, nearest first.
pub fn nearest_first(visible: Range<usize>, page: usize, count: usize) -> Vec<usize> {
    let ahead = visible.end.min(count)..(visible.end + page).min(count);
    let behind = visible.start.saturating_sub(page)..visible.start;
    visible
        .clone()
        .take_while(|index| *index < count)
        .chain(ahead)
        .chain(behind.rev())
        .collect()
}

/// One pack per cache folder for the app's lifetime: two `ThumbPack`s on one folder would overwrite each other's records.
pub fn open_pack(cache: Option<std::path::PathBuf>) -> Option<Arc<Mutex<ThumbPack>>> {
    let folder = cache?;
    std::fs::create_dir_all(&folder).ok()?;
    match ThumbPack::open(&folder, PackLimits::default()) {
        Ok(pack) => Some(Arc::new(Mutex::new(pack))),
        Err(error) => {
            eprintln!("maple-desktop: thumbnail pack unavailable: {error}");
            None
        }
    }
}

impl Tiles {
    pub fn new(
        photos: Arc<[Photo]>,
        workers: usize,
        pack: Option<Arc<Mutex<ThumbPack>>>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let shared_pack = pack.clone();
        let job: Job = Box::new(move |index: &usize| {
            let photo = photos.get(*index)?;
            hot_tier::thumbnail(photo, shared_pack.as_deref()).ok()
        });
        Self {
            loader: Loader::new(workers, job, Box::new(wake)),
            budget: DecodedBudget::new(DECODED_BUDGET_BYTES),
            pack,
            images: HashMap::new(),
            failed: HashSet::new(),
            stale: HashSet::new(),
            wanted: None,
            produced: 0,
        }
    }

    /// `visible` is a range of grid positions and `shown` maps each position to its photo,
    /// so a filtered grid loads only what it shows. Cheap when nothing changed, so the
    /// grid can call it every frame.
    pub fn want(
        &mut self,
        visible: Range<usize>,
        page: usize,
        shown: &Arc<[usize]>,
    ) -> Vec<Arc<RenderImage>> {
        let unchanged = self
            .wanted
            .as_ref()
            .is_some_and(|(range, order)| *range == visible && Arc::ptr_eq(order, shown));
        if unchanged {
            return Vec::new();
        }
        self.wanted = Some((visible.clone(), shown.clone()));
        let order: Vec<usize> = nearest_first(visible, page, shown.len())
            .into_iter()
            .map(|position| shown[position])
            .collect();
        let evicted = self.budget.set_pins(GRID, order.iter().copied());
        let wanted: Vec<usize> = order
            .into_iter()
            .filter(|index| {
                let missing = self.budget.peek(index).is_none() || self.stale.contains(index);
                missing && !self.failed.contains(index)
            })
            .collect();
        self.loader.set_wanted(wanted);
        self.forget(evicted)
    }

    /// Moves finished tiles into the budget; returns the images it evicted, for the window to free.
    pub fn settle(&mut self) -> Vec<Arc<RenderImage>> {
        let mut evicted = Vec::new();
        let mut replaced = Vec::new();
        for delivery in self.loader.drain() {
            self.produced += 1;
            match delivery.value {
                Some(pixels) => {
                    let bytes = pixels.bytes();
                    self.stale.remove(&delivery.key);
                    replaced.extend(self.images.insert(delivery.key, pixels.image.clone()));
                    evicted.extend(self.budget.insert(delivery.key, pixels, bytes));
                }
                None if self.stale.remove(&delivery.key) => {}
                None => {
                    self.failed.insert(delivery.key);
                }
            }
        }
        replaced.extend(self.forget(evicted));
        replaced
    }

    /// Loads `index` again because its photo or its edits changed; what is shown stays
    /// until the new tile arrives.
    pub fn renew(&mut self, index: usize) {
        self.failed.remove(&index);
        if self.budget.peek(&index).is_some() {
            self.stale.insert(index);
        }
        self.loader.forget(&index);
        self.wanted = None;
    }

    /// Evicted tiles may load again when scrolled back to.
    fn forget(&mut self, evicted: Vec<usize>) -> Vec<Arc<RenderImage>> {
        evicted
            .into_iter()
            .filter_map(|index| {
                self.loader.forget(&index);
                self.images.remove(&index)
            })
            .collect()
    }

    pub fn tile(&mut self, index: usize) -> Tile<'_> {
        if self.failed.contains(&index) {
            return Tile::Failed;
        }
        self.budget.get(&index).map_or(Tile::Pending, Tile::Ready)
    }

    /// Every image this folder uploaded, for the window to free before the folder is replaced.
    pub fn release(mut self) -> Vec<Arc<RenderImage>> {
        self.images.drain().map(|(_, image)| image).collect()
    }

    pub fn produced(&self) -> usize {
        self.produced
    }

    pub fn held_bytes(&self) -> usize {
        self.budget.used_bytes()
    }
}

impl Drop for Tiles {
    fn drop(&mut self) {
        if let Some(pack) = self.pack.as_ref() {
            let _ = pack
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .save_index();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::nearest_first;

    #[test]
    fn visible_tiles_come_first_then_the_page_ahead_then_behind() {
        assert_eq!(nearest_first(4..6, 2, 100), vec![4, 5, 6, 7, 3, 2]);
        assert_eq!(nearest_first(0..3, 2, 4), vec![0, 1, 2, 3]);
    }
}
