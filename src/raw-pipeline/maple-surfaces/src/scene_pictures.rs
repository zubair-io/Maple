//! One photo's tile: its picture, and what the host shows on it.

use super::Look;
use super::FULL_MARK_TILE;
use super::NO_MARGIN;
use crate::atlas::Slot;
use crate::atlas::Tile;
use crate::grid::GridModel;
use crate::grid::TileInstance;
use crate::grid::KIND_FAILED;
use crate::grid::KIND_FRAME;
use crate::grid::KIND_IMAGE;
use crate::grid::KIND_LOADING;
use crate::grid::KIND_MARK;
use crate::grid::KIND_WHOLE;
use crate::zoom::Rect;

impl GridModel {
    /// Draws a photo's tile: its picture, and what the host shows on it.
    pub(super) fn push_photo(
        &self,
        tiles: &mut Vec<TileInstance>,
        photo: u32,
        rect: Rect,
        look: Look,
    ) {
        let id = self.folders + photo;
        let shown = self.look(id);
        let fit = (rect.width.min(rect.height) / FULL_MARK_TILE).min(1.0);
        let inset = if shown.is_framed {
            self.frame_inset * fit
        } else {
            0.0
        };
        let marked = Look {
            opacity: look.opacity,
            radius: 0.0,
            margin: NO_MARGIN,
            ..look
        };
        let pictured = Look {
            opacity: look.opacity * shown.opacity,
            ..look
        };
        if shown.is_framed {
            tiles.push(self.instance(rect, look, KIND_FRAME, [0.0; 4], 0, false));
        }
        if inset > 0.0 {
            let within = Rect {
                x: rect.x + inset,
                y: rect.y + inset,
                width: (rect.width - inset * 2.0).max(1.0),
                height: (rect.height - inset * 2.0).max(1.0),
            };
            let drawn_back = Look {
                margin: NO_MARGIN,
                ..pictured
            };
            self.push_picture(tiles, id, within, drawn_back);
        } else {
            self.push_picture(tiles, id, rect, pictured);
        }
        for (corner, number) in shown.marks.iter().enumerate() {
            let at = (*number as usize).checked_sub(1);
            let Some(mark) = at.and_then(|at| self.marks.get(at).copied().flatten()) else {
                continue;
            };
            let (width, height) = (
                mark.width as f32 / self.scale * fit,
                mark.height as f32 / self.scale * fit,
            );
            let (is_right, is_low) = (corner % 2 == 1, corner >= 2);
            let place = Rect {
                x: rect.x + f32::from(u8::from(is_right)) * (rect.width - width),
                y: rect.y + f32::from(u8::from(is_low)) * (rect.height - height),
                width,
                height,
            };
            let uv = mark.uv(u32::from(*number));
            tiles.push(self.instance(place, marked, KIND_MARK, uv, 0, false));
        }
    }

    /// Fills `rect` with a photo, from its middle. A whole photo is used where
    /// the atlas has too few pixels or none.
    fn push_picture(&self, tiles: &mut Vec<TileInstance>, id: u32, rect: Rect, look: Look) {
        let is_selected = self.is_selected(id);
        let tile = self.tile_of.get(&id).copied();
        let side = rect.width.min(rect.height);
        let is_square = rect.width.max(rect.height) - side < 0.5;
        let is_enough = if self.shape.holds_photos() {
            !self.is_large(rect.width, rect.height)
        } else {
            is_square
        };
        let whole = self.wholes.get(id).filter(|_| !is_enough || tile.is_none());
        if let Some(whole) = whole {
            let texture = self.wholes.shape().side as f32;
            let uv = middle(rect, whole.width, whole.height).map(|at| at / texture);
            tiles.push(self.instance(rect, look, KIND_WHOLE, uv, whole.layer, is_selected));
            return;
        }
        let Some(tile) = tile else {
            let kind = if self.failed.contains(&id) {
                KIND_FAILED
            } else {
                KIND_LOADING
            };
            tiles.push(self.instance(rect, look, kind, [0.0; 4], 0, is_selected));
            return;
        };
        if is_square || self.shape.holds_photos() {
            tiles.push(self.pictured(rect, look, tile, is_selected));
            return;
        }
        tiles.push(self.instance(rect, look, KIND_LOADING, [0.0; 4], 0, is_selected));
        let square = Rect {
            x: rect.x + (rect.width - side) / 2.0,
            y: rect.y + (rect.height - side) / 2.0,
            width: side,
            height: side,
        };
        let look = Look {
            radius: 0.0,
            margin: NO_MARGIN,
            ..look
        };
        tiles.push(self.pictured(square, look, tile, false));
    }

    fn pictured(&self, rect: Rect, look: Look, tile: Tile, is_selected: bool) -> TileInstance {
        let [left, top, right, bottom] = middle(rect, tile.width, tile.height);
        let uv = if tile.is_turned() {
            self.atlas_uv(tile.slot, [top, left, bottom, right])
        } else {
            self.atlas_uv(tile.slot, [left, top, right, bottom])
        };
        TileInstance {
            turned: u32::from(tile.is_turned()),
            ..self.instance(rect, look, KIND_IMAGE, uv, tile.slot.layer, is_selected)
        }
    }

    /// Texture coordinates of a box within a slot's cell, in pixels.
    fn atlas_uv(&self, slot: Slot, [left, top, right, bottom]: [f32; 4]) -> [f32; 4] {
        let (x, y) = self.shape.origin(slot);
        let (width, height) = self.shape.size();
        let (x, y, width, height) = (x as f32, y as f32, width as f32, height as f32);
        [
            (x + left) / width,
            (y + top) / height,
            (x + right) / width,
            (y + bottom) / height,
        ]
    }

    /// A folder fills only the top of its cell: see
    /// [`crate::layout::folder_pixels`].
    pub(super) fn push_folder(
        &self,
        tiles: &mut Vec<TileInstance>,
        id: u32,
        rect: Rect,
        look: Look,
    ) {
        let is_selected = self.is_selected(id);
        let Some(tile) = self.tile_of.get(&id) else {
            tiles.push(self.instance(rect, look, KIND_LOADING, [0.0; 4], 0, is_selected));
            return;
        };
        let (width, height) = crate::layout::folder_pixels(self.shape.cell);
        let texels = [0.5, 0.5, width as f32 - 0.5, height as f32 - 0.5];
        let uv = self.atlas_uv(tile.slot, texels);
        tiles.push(self.instance(rect, look, KIND_IMAGE, uv, tile.slot.layer, is_selected));
    }
}

/// The largest part of a picture that has the shape of `rect`, from its
/// middle, in pixels: left, top, right, bottom. It stays half a pixel inside,
/// so linear filtering never reads what is beside the picture.
fn middle(rect: Rect, width: u32, height: u32) -> [f32; 4] {
    let (width, height) = (width as f32, height as f32);
    let shown = (width / rect.width).min(height / rect.height);
    let (across, down) = (rect.width * shown, rect.height * shown);
    let (left, top) = ((width - across) / 2.0, (height - down) / 2.0);
    [left + 0.5, top + 0.5, left + across - 0.5, top + down - 0.5]
}
