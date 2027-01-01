//! What a host shows on a photo's tile: a check, a rating, a dot. The host
//! draws each different mark once, with its own fonts and icons, and then
//! says which tiles carry it.

/// Pixels a mark's picture may take up.
pub const MARK_WIDTH: u32 = 384;
pub const MARK_HEIGHT: u32 = 128;
pub(crate) const MARKS_ACROSS: u32 = 5;
pub(crate) const MARKS_DOWN: u32 = 12;
pub(crate) const MARKS_SIZE: (u32, u32) = (MARKS_ACROSS * MARK_WIDTH, MARKS_DOWN * MARK_HEIGHT);
/// Marks are numbered from 1; 0 is none.
pub const MOST_MARKS: u32 = MARKS_ACROSS * MARKS_DOWN;

/// The size of a mark's picture, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub width: u32,
    pub height: u32,
}

impl Mark {
    #[must_use]
    pub fn fits(&self) -> bool {
        (1..=MARK_WIDTH).contains(&self.width) && (1..=MARK_HEIGHT).contains(&self.height)
    }

    pub(crate) fn origin(number: u32) -> (u32, u32) {
        let at = number.saturating_sub(1).min(MOST_MARKS - 1);
        (
            at % MARKS_ACROSS * MARK_WIDTH,
            at / MARKS_ACROSS * MARK_HEIGHT,
        )
    }

    /// Half a pixel inside the picture, so linear filtering never reads what
    /// is beside it.
    pub(crate) fn uv(&self, number: u32) -> [f32; 4] {
        let (x, y) = Self::origin(number);
        let (across, down) = MARKS_SIZE;
        [
            (x as f32 + 0.5) / across as f32,
            (y as f32 + 0.5) / down as f32,
            ((x + self.width) as f32 - 0.5) / across as f32,
            ((y + self.height) as f32 - 0.5) / down as f32,
        ]
    }
}

/// How one photo's tile looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileLook {
    /// The marks in the corners: top left, top right, bottom left, bottom
    /// right.
    pub marks: [u8; 4],
    /// How visible the photo is; its marks stay as they are.
    pub opacity: f32,
    /// Outlined as a checked photo, and drawn back from the outline.
    pub is_framed: bool,
}

impl TileLook {
    pub const PLAIN: Self = Self {
        marks: [0; 4],
        opacity: 1.0,
        is_framed: false,
    };

    /// A look as the hosts pass it: six bits for each corner's mark from the
    /// lowest up, one for the frame, and seven for the opacity in percent.
    #[must_use]
    pub fn from_bits(bits: u32) -> Self {
        let mark = |corner: u32| (bits >> (corner * 6) & 0x3f) as u8;
        Self {
            marks: [mark(0), mark(1), mark(2), mark(3)],
            opacity: ((bits >> 25) as f32 / 100.0).min(1.0),
            is_framed: bits >> 24 & 1 == 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_fits_in_one_number() {
        let bits = 1 | 60 << 6 | 7 << 18 | 1 << 24 | 40 << 25;
        let look = TileLook {
            marks: [1, 60, 0, 7],
            opacity: 0.4,
            is_framed: true,
        };
        assert_eq!(TileLook::from_bits(bits), look);
        assert_eq!(TileLook::from_bits(100 << 25), TileLook::PLAIN);
    }
}
