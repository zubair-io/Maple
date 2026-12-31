//! Where a buffer that holds part of a developed frame sits in it (#6933).

/// A buffer cut out of a larger developed frame, in that frame's pixels and
/// framing: what every stage whose result depends on a pixel's place needs.
/// The host carries enough margin for the neighbourhood stages, and must not
/// pass a window with dehaze engaged (its map is measured over the frame).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameWindow {
    pub origin: (u32, u32),
    pub frame: (u32, u32),
}

impl FrameWindow {
    pub(crate) fn resolve(window: Option<Self>, dims: (u32, u32)) -> Self {
        window.unwrap_or(Self {
            origin: (0, 0),
            frame: dims,
        })
    }
}
