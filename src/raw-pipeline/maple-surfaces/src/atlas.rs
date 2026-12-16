//! Fixed-size square cells in a layered texture, one tile each.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Slot {
    pub layer: u32,
    pub column: u32,
    pub row: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasShape {
    pub cell: u32,
    pub cells_per_side: u32,
    pub layers: u32,
}

impl AtlasShape {
    #[must_use]
    pub fn side(&self) -> u32 {
        self.cell * self.cells_per_side
    }

    #[must_use]
    pub fn capacity(&self) -> u32 {
        self.cells_per_side * self.cells_per_side * self.layers
    }

    #[must_use]
    pub fn cell_bytes(&self) -> usize {
        (self.cell * self.cell * 4) as usize
    }

    /// Texture coordinates of a slot, inset half a texel so linear filtering
    /// never reads a neighbour.
    #[must_use]
    pub fn uv(&self, slot: Slot) -> [f32; 4] {
        let side = self.side() as f32;
        let x = (slot.column * self.cell) as f32;
        let y = (slot.row * self.cell) as f32;
        let cell = self.cell as f32;
        [
            (x + 0.5) / side,
            (y + 0.5) / side,
            (x + cell - 0.5) / side,
            (y + cell - 0.5) / side,
        ]
    }
}

#[derive(Debug)]
pub struct SlotAllocator {
    free: Vec<Slot>,
}

impl SlotAllocator {
    #[must_use]
    pub fn new(shape: AtlasShape) -> Self {
        let free = (0..shape.layers)
            .rev()
            .flat_map(|layer| {
                (0..shape.cells_per_side).rev().flat_map(move |row| {
                    (0..shape.cells_per_side)
                        .rev()
                        .map(move |column| Slot { layer, column, row })
                })
            })
            .collect();
        Self { free }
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
