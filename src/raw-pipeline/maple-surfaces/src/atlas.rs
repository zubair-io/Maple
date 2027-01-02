//! Fixed-size cells in a layered texture, one tile each.
//!
//! An atlas of [`AtlasShape::squares`] holds square crops that fill their
//! cells. An atlas of [`AtlasShape::photos`] holds whole photos, each in its
//! cell's top left corner; a photo taller than wide lies on its side there.

use crate::contract::PHOTO_LONG;
use crate::contract::PHOTO_SHORT;

/// A whole photo's cell, in pixels.
pub const PHOTO_CELL: (u32, u32) = (PHOTO_LONG, PHOTO_SHORT);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Slot {
    pub layer: u32,
    pub column: u32,
    pub row: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasShape {
    /// A cell's width, which is its longer side.
    pub cell: u32,
    pub cell_height: u32,
    pub columns: u32,
    pub rows: u32,
    pub layers: u32,
}

impl AtlasShape {
    #[must_use]
    pub fn squares(cell: u32, cells_per_side: u32, layers: u32) -> Self {
        Self {
            cell,
            cell_height: cell,
            columns: cells_per_side,
            rows: cells_per_side,
            layers,
        }
    }

    /// Room for at least `slots` whole photos, in layers no larger than
    /// `max_side`, as far as `max_layers` allows.
    #[must_use]
    pub fn photos(slots: u32, max_side: u32, max_layers: u32) -> Self {
        let (cell, cell_height) = PHOTO_CELL;
        // Twice a cell's width is three times its height.
        let blocks = (max_side / (cell * 2)).max(1);
        let (columns, rows) = (blocks * 2, blocks * 3);
        let layers = slots.div_ceil(columns * rows).clamp(1, max_layers.max(1));
        Self {
            cell,
            cell_height,
            columns,
            rows,
            layers: without_cube(layers, max_layers),
        }
    }

    /// The same cells in enough layers for `slots`, or `None` when
    /// `max_layers` allows no more than there are.
    #[must_use]
    pub fn grown(&self, slots: u32, max_layers: u32) -> Option<Self> {
        let layers = slots
            .div_ceil(self.columns * self.rows)
            .min(max_layers.max(1));
        let layers = without_cube(layers, max_layers);
        (layers > self.layers).then_some(Self { layers, ..*self })
    }

    /// Whether the cells hold whole photos rather than square crops.
    #[must_use]
    pub fn holds_photos(&self) -> bool {
        self.cell != self.cell_height
    }

    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.cell * self.columns, self.cell_height * self.rows)
    }

    #[must_use]
    pub fn capacity(&self) -> u32 {
        self.columns * self.rows * self.layers
    }

    #[must_use]
    pub fn cell_bytes(&self) -> usize {
        (self.cell * self.cell_height * 4) as usize
    }

    /// Whether a photo of this size fits in a cell, upright or on its side.
    #[must_use]
    pub fn fits(&self, width: u32, height: u32) -> bool {
        let (long, short) = (width.max(height), width.min(height));
        short > 0 && long <= self.cell && short <= self.cell_height
    }

    /// Where a slot's cell starts, in pixels.
    #[must_use]
    pub fn origin(&self, slot: Slot) -> (u32, u32) {
        (slot.column * self.cell, slot.row * self.cell_height)
    }
}

/// On OpenGL, wgpu takes a square texture of 6, 12, … layers for a cube map,
/// which can't be drawn from as an array.
pub(crate) fn without_cube(layers: u32, max_layers: u32) -> u32 {
    match layers % 6 {
        0 if layers < max_layers => layers + 1,
        0 => layers - 1,
        _ => layers,
    }
}

/// A picture in the atlas, as large as it was delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub slot: Slot,
    pub width: u32,
    pub height: u32,
}

impl Tile {
    /// Whether the picture lies on its side in the cell.
    #[must_use]
    pub fn is_turned(&self) -> bool {
        self.height > self.width
    }
}

#[derive(Debug)]
pub struct SlotAllocator {
    free: Vec<Slot>,
}

impl SlotAllocator {
    #[must_use]
    pub fn new(shape: AtlasShape) -> Self {
        Self {
            free: Self::slots(shape, 0),
        }
    }

    /// Adds the layers that `shape` has beyond `layers`.
    pub fn grow(&mut self, shape: AtlasShape, layers: u32) {
        self.free.extend(Self::slots(shape, layers));
    }

    fn slots(shape: AtlasShape, from_layer: u32) -> Vec<Slot> {
        (from_layer..shape.layers)
            .rev()
            .flat_map(|layer| {
                (0..shape.rows).rev().flat_map(move |row| {
                    (0..shape.columns)
                        .rev()
                        .map(move |column| Slot { layer, column, row })
                })
            })
            .collect()
    }

    pub fn take(&mut self) -> Option<Slot> {
        self.free.pop()
    }

    pub fn give_back(&mut self, slot: Slot) {
        self.free.push(slot);
    }

    #[must_use]
    pub fn free_count(&self) -> usize {
        self.free.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_layers_are_square_and_never_a_cube_map() {
        for slots in 1..900 {
            let shape = AtlasShape::photos(slots, 4096, 256);
            let (width, height) = shape.size();
            assert_eq!(width, height);
            assert!(width <= 4096 && shape.layers % 6 != 0);
            assert!(shape.capacity() >= slots);
        }
        assert_eq!(AtlasShape::photos(10_000, 2048, 12).layers, 11);
    }

    #[test]
    fn a_photo_fits_upright_or_on_its_side() {
        let shape = AtlasShape::photos(10, 2048, 256);
        assert!(shape.fits(480, 320) && shape.fits(320, 480) && shape.fits(320, 320));
        assert!(!shape.fits(400, 400) && !shape.fits(481, 10) && !shape.fits(0, 10));
    }
}
