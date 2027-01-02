//! The host's labels among the photos; see [`crate::labels`].

use std::ops::Range;

use super::scene::Look;
use super::GridModel;
use super::TileInstance;
use super::KIND_LABEL;
use crate::labels::Label;
use crate::labels::LabelPicture;
use crate::labels::LabelShape;
use crate::zoom::Rect;

impl GridModel {
    /// What the host shows between its photos and above them, from the top
    /// down. Labels above the photos always show; the others only while the
    /// photos are where the host put them, or on their way to it. Returns
    /// false when they can't be drawn.
    pub fn set_labels(&mut self, labels: Vec<Label>) -> bool {
        self.dirty = true;
        self.labels.set(labels, self.layout.height, self.scale)
    }

    /// The size of the texture for the labels, once there are any.
    #[must_use]
    pub fn label_shape(&self) -> Option<LabelShape> {
        self.labels.shape()
    }

    /// The next label whose picture the host draws: one on screen, or else,
    /// unless `is_on_screen`, one that a scroll soon reaches.
    #[must_use]
    pub fn next_label(&self, is_on_screen: bool) -> Option<u32> {
        let on_screen = self.labels.missing(self.labels_around(0.0));
        if is_on_screen {
            return on_screen;
        }
        on_screen.or_else(|| self.labels.missing(self.labels_around(0.5)))
    }

    /// The labels on screen and up to `pages` screens from it.
    fn labels_around(&self, pages: f32) -> Range<u32> {
        let top = self.visual_scroll();
        let height = self.layout.height;
        self.labels
            .between(top - pages * height, top + (1.0 + pages) * height)
    }

    /// The host drew a label; returns where its pixels go.
    pub fn deliver_label(&mut self, id: u32, width: u32, height: u32) -> Option<LabelPicture> {
        let on_screen = self.labels_around(0.0);
        let keep = if on_screen.contains(&id) {
            on_screen
        } else {
            self.labels_around(0.5)
        };
        self.dirty = true;
        self.labels.deliver(id, (width, height), keep)
    }

    /// The labels above the photos, and at rest those between them.
    pub(super) fn push_labels(&self, tiles: &mut Vec<TileInstance>, scroll: f32) {
        let shows_all = self.layout.is_placed() && !self.is_zooming();
        for id in self.labels.between(scroll, scroll + self.layout.height) {
            let Some(label) = self.labels.get(id) else {
                continue;
            };
            if shows_all || label.rect.y < self.head {
                let top = label.rect.y - scroll;
                self.push_label(tiles, label, (label.rect.x, top), 1.0, Look::PLAIN);
            }
        }
    }

    /// A label with its top left corner `at`, on whole pixels when it has its
    /// own size, so text stays sharp.
    pub(super) fn push_label(
        &self,
        tiles: &mut Vec<TileInstance>,
        label: &Label,
        at: (f32, f32),
        size: f32,
        look: Look,
    ) {
        let (Some(picture), Some(shape)) = (self.labels.picture(label.key), self.label_shape())
        else {
            return;
        };
        let pixel = |value: f32| {
            if size == 1.0 {
                (value * self.scale).round() / self.scale
            } else {
                value
            }
        };
        let (width, height) = (picture.width as f32, picture.height as f32);
        let rect = Rect {
            x: pixel(at.0),
            y: pixel(at.1),
            width: width * size / self.scale,
            height: height * size / self.scale,
        };
        let uv = [
            0.0,
            0.0,
            width / shape.width as f32,
            height / shape.height as f32,
        ];
        tiles.push(self.instance(rect, look, KIND_LABEL, uv, picture.layer, false));
    }
}

#[cfg(test)]
#[path = "grid_labels_tests.rs"]
mod tests;
