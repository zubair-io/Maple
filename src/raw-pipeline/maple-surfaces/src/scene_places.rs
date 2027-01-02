//! The host's own places around a pinched photo.

use std::cmp::Ordering;

use super::Look;
use super::Scene;
use super::NO_MARGIN;
use crate::grid::GridModel;
use crate::grid::TileInstance;
use crate::places::Places;
use crate::zoom::smooth;
use crate::zoom::Anchor;
use crate::zoom::Rect;

/// The host's places as they are around the pinched photo.
pub(super) struct PlacedScene<'a> {
    places: &'a Places,
    photo: u32,
    line: u32,
    /// The pinched photo where the host put it.
    own: Rect,
    scale: f32,
    middle: (f32, f32),
    /// How much further the pinched photo reaches on each side than it would
    /// in its own shape.
    push: (f32, f32),
}

impl<'a> PlacedScene<'a> {
    pub(super) fn new(places: &'a Places, scene: &Scene) -> Self {
        let Anchor { photo, rect, .. } = scene.anchor;
        let own = places.rect(photo).unwrap_or(rect);
        let scale = scene.anchor.tile / (own.width * own.height).sqrt();
        Self {
            places,
            photo,
            line: places.line_of(photo),
            own,
            scale,
            middle: (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0),
            push: (
                (rect.width - own.width * scale) / 2.0,
                (rect.height - own.height * scale) / 2.0,
            ),
        }
    }

    fn y(&self, y: f32, line: u32) -> f32 {
        let at = self.middle.1 + (y - self.own.y - self.own.height / 2.0) * self.scale;
        match line.cmp(&self.line) {
            Ordering::Less => at - self.push.1,
            Ordering::Equal => at,
            Ordering::Greater => at + self.push.1,
        }
    }

    fn line_top(&self, line: u32) -> f32 {
        self.y(self.places.line_top(line), line)
    }

    /// The top of everything the host placed.
    pub(super) fn top(&self) -> f32 {
        self.y(0.0, 0)
    }

    fn rect(&self, photo: u32) -> Rect {
        let rect = self.places.rect(photo).unwrap_or_default();
        let line = self.places.line_of(photo);
        let x = self.middle.0 + (rect.x - self.own.x - self.own.width / 2.0) * self.scale;
        let push = match photo.cmp(&self.photo) {
            Ordering::Less if line == self.line => -self.push.0,
            Ordering::Greater if line == self.line => self.push.0,
            _ => 0.0,
        };
        Rect {
            x: x + push,
            y: self.y(rect.y, line),
            width: rect.width * self.scale,
            height: rect.height * self.scale,
        }
    }
}

impl GridModel {
    /// The host's own places, scaled around the pinched photo. Lines go on
    /// past their ends, as rows of squares do.
    pub(super) fn push_placed(
        &self,
        tiles: &mut Vec<TileInstance>,
        scene: &Scene,
        places: &Places,
        look: Look,
    ) {
        let placed = PlacedScene::new(places, scene);
        let gap = self.spacing.gap * placed.scale;
        let look = Look {
            margin: gap,
            ..look
        };
        let away = ((scene.place - 1.0).abs() / 0.1)
            .max((scene.anchor.rect.x - placed.own.x).abs() / 16.0);
        let past_end = Look {
            opacity: smooth(away),
            ..look
        };
        let width = self.layout.width;
        let line = |line: u32, tiles: &mut Vec<TileInstance>| {
            let photos = places.line_start(line)..places.line_start(line + 1);
            for photo in photos.clone().filter(|photo| *photo != placed.photo) {
                self.push_photo(tiles, photo, placed.rect(photo), look);
            }
            let (first, last) = (placed.rect(photos.start), placed.rect(photos.end - 1));
            let beside = |photo: u32, x: f32| {
                let own = places.rect(photo).unwrap_or_default();
                Rect {
                    x,
                    width: own.width / own.height * first.height,
                    ..first
                }
            };
            let after = (photos.end..places.count()).scan(last.x + last.width + gap, |x, photo| {
                let place = beside(photo, *x);
                *x += place.width + gap;
                Some((photo, place))
            });
            let after_end = after.take_while(|(_, place)| place.x < width).fold(
                last.x + last.width + gap,
                |_, (photo, place)| {
                    self.push_photo(tiles, photo, place, past_end);
                    place.x + place.width + gap
                },
            );
            let before = (0..photos.start).rev().scan(first.x - gap, |end, photo| {
                let place = beside(photo, 0.0);
                let place = Rect {
                    x: *end - place.width,
                    ..place
                };
                *end = place.x - gap;
                Some((photo, place))
            });
            let before_start = before
                .take_while(|(_, place)| place.x + place.width + gap > 0.0)
                .fold(first.x, |_, (photo, place)| {
                    self.push_photo(tiles, photo, place, past_end);
                    place.x
                });
            for (left, right) in [(0.0, before_start), (after_end, width)] {
                if right > left {
                    let rect = Rect {
                        x: left,
                        width: right - left,
                        ..first
                    };
                    self.push_ground(
                        tiles,
                        rect,
                        Look {
                            margin: 0.0,
                            ..look
                        },
                    );
                }
            }
            first.y + first.height + gap
        };
        let lines = places.line_count();
        let end = (placed.line..lines)
            .take_while(|at| placed.line_top(*at) < self.layout.height)
            .fold(f32::MAX, |end, at| {
                self.push_gap(tiles, end, placed.line_top(at), look);
                line(at, tiles)
            });
        let first = (0..placed.line)
            .rev()
            .take_while(|at| placed.line_top(*at + 1) > 0.0)
            .fold(placed.line_top(placed.line), |below, at| {
                let end = line(at, tiles);
                self.push_gap(tiles, end, below, look);
                placed.line_top(at)
            });
        self.push_ground_around(tiles, first, end, look);
        self.push_labels_between(tiles, &placed, look, 1.0 - past_end.opacity);
    }

    /// The labels between the lines, which give way to the photos that lines
    /// go on with.
    fn push_labels_between(
        &self,
        tiles: &mut Vec<TileInstance>,
        placed: &PlacedScene<'_>,
        look: Look,
        opacity: f32,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let look = Look {
            opacity,
            margin: NO_MARGIN,
            ..look
        };
        let height = self.layout.height;
        for label in self.labels.iter().filter(|label| label.rect.y >= self.head) {
            let y = label.rect.y - self.head;
            let top = placed.y(y, placed.places.line_from(y));
            if top < height && top + label.rect.height * placed.scale > 0.0 {
                let x = placed.middle.0
                    + (label.rect.x - placed.own.x - placed.own.width / 2.0) * placed.scale;
                self.push_label(tiles, label, (x, top), placed.scale, look);
            }
        }
    }

    /// Clears what a fading level has between two of its lines.
    fn push_gap(&self, tiles: &mut Vec<TileInstance>, top: f32, bottom: f32, look: Look) {
        if bottom > top {
            let rect = Rect {
                x: 0.0,
                y: top,
                width: self.layout.width,
                height: bottom - top,
            };
            self.push_ground(
                tiles,
                rect,
                Look {
                    margin: 0.0,
                    ..look
                },
            );
        }
    }
}
