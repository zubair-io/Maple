//! Pictures the host draws once with its own fonts, such as a day's name or a
//! folder's tile, which the grid then moves with the photos. A host's views
//! over the surface can reach the screen a frame before or after it, so what
//! scrolls between photos has to be drawn in the surface too.

use std::ops::Range;

use crate::zoom::Rect;

const LAYER_BYTES: u64 = 32 << 20;
const LEAST_LAYERS: u32 = 24;
const SPARE_LAYERS: u32 = 128;
/// What every graphics driver allows.
const MOST_LAYERS: u32 = 256;

/// One label, in points from the top of the grid's content.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Label {
    /// Labels with the same key share their picture, so the key changes
    /// whenever the picture would.
    pub key: u64,
    pub rect: Rect,
}

/// The texture array that holds the pictures, one to a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelShape {
    pub width: u32,
    pub height: u32,
    pub layers: u32,
}

impl LabelShape {
    /// Room for the `on_screen` labels a reader can see at once, and for as
    /// many more as the memory for them allows.
    fn of(labels: &[Label], on_screen: u32, scale: f32) -> Option<Self> {
        let most = |side: fn(&Rect) -> f32| {
            let side = labels.iter().map(|label| side(&label.rect));
            (side.fold(1.0, f32::max) * scale).ceil() as u32
        };
        let height = most(|rect| rect.height);
        // On OpenGL, wgpu takes a square array of six layers for a cube.
        let width = most(|rect| rect.width).max(height + 1);
        let layer = u64::from(width) * u64::from(height) * 4;
        let spare = ((LAYER_BYTES / layer) as u32).clamp(LEAST_LAYERS, SPARE_LAYERS);
        let layers = spare.max(on_screen).min(MOST_LAYERS);
        (!labels.is_empty()).then_some(Self {
            width,
            height,
            layers,
        })
    }

    fn holds(&self, other: &Self) -> bool {
        self.width >= other.width && self.height >= other.height && self.layers >= other.layers
    }
}

/// A picture in its layer, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelPicture {
    pub layer: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Labels {
    list: Vec<Label>,
    tallest: f32,
    shape: Option<LabelShape>,
    held: Vec<Option<(u64, LabelPicture)>>,
}

impl Labels {
    /// `labels` go down the content. Pictures whose keys stay are kept.
    /// Returns false when a label is not a number or is above the one before.
    pub(crate) fn set(&mut self, labels: Vec<Label>, height: f32, scale: f32) -> bool {
        let is_sound = |label: &Label| {
            let Rect {
                x,
                y,
                width,
                height,
            } = label.rect;
            [x, y, width, height].iter().all(|value| value.is_finite())
        };
        let is_in_order = labels
            .windows(2)
            .all(|pair| pair[0].rect.y <= pair[1].rect.y);
        if !is_in_order || !labels.iter().all(is_sound) {
            return false;
        }
        self.tallest = labels
            .iter()
            .map(|label| label.rect.height)
            .fold(0.0, f32::max);
        self.list = labels;
        self.fit(height, scale);
        true
    }

    /// Makes room for the labels on a screen `height` points tall.
    pub(crate) fn fit(&mut self, height: f32, scale: f32) {
        let Some(needed) = LabelShape::of(&self.list, self.most_on_screen(height), scale) else {
            return;
        };
        if !self.shape.is_some_and(|shape| shape.holds(&needed)) {
            self.shape = Some(needed);
            self.held.clear();
            self.held.resize(needed.layers as usize, None);
        }
    }

    /// The most labels that any scroll position can show.
    fn most_on_screen(&self, height: f32) -> u32 {
        let from = self.list.iter().map(|label| label.rect.y);
        from.map(|top| self.between(top, top + self.tallest + height).len() as u32)
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn shape(&self) -> Option<LabelShape> {
        self.shape
    }

    pub(crate) fn get(&self, id: u32) -> Option<&Label> {
        self.list.get(id as usize)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Label> {
        self.list.iter()
    }

    pub(crate) fn picture(&self, key: u64) -> Option<LabelPicture> {
        let held = self.held.iter().flatten();
        held.into_iter()
            .find(|(held, _)| *held == key)
            .map(|(_, picture)| *picture)
    }

    /// The labels that may reach into a stretch of the content.
    pub(crate) fn between(&self, top: f32, bottom: f32) -> Range<u32> {
        let first = self
            .list
            .partition_point(|label| label.rect.y + self.tallest <= top);
        let end = self.list.partition_point(|label| label.rect.y < bottom);
        first as u32..end.max(first) as u32
    }

    pub(crate) fn missing(&self, mut ids: Range<u32>) -> Option<u32> {
        ids.find(|id| {
            self.get(*id)
                .is_some_and(|label| self.picture(label.key).is_none())
        })
    }

    /// A layer for the picture of `id`, which takes the place of one that no
    /// label in `keep` needs. None when there is no room or it is too large.
    pub(crate) fn deliver(
        &mut self,
        id: u32,
        (width, height): (u32, u32),
        keep: Range<u32>,
    ) -> Option<LabelPicture> {
        let key = self.get(id)?.key;
        let shape = self.shape?;
        if width == 0 || height == 0 || width > shape.width || height > shape.height {
            return None;
        }
        let is_kept = |key: u64| {
            keep.clone()
                .any(|id| self.get(id).is_some_and(|label| label.key == key))
        };
        let own = |held: &Option<(u64, LabelPicture)>| held.is_some_and(|(held, _)| held == key);
        let layer = self
            .held
            .iter()
            .position(own)
            .or_else(|| self.held.iter().position(Option::is_none))
            .or_else(|| {
                self.held
                    .iter()
                    .position(|held| held.is_some_and(|(key, _)| !is_kept(key)))
            })?;
        let picture = LabelPicture {
            layer: layer as u32,
            width,
            height,
        };
        self.held[layer] = Some((key, picture));
        Some(picture)
    }
}
