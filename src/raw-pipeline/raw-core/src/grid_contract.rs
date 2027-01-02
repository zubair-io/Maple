//! What the shared photo grid (`maple-surfaces`) and its hosts agree on, in
//! the hosts' languages through codegen.

/// Names and values, in pixels or bits.
pub const GRID_CONTRACT: &[(&str, u32)] = &[
    // The largest picture of a photo a host delivers, either way up.
    ("PHOTO_LONG", 480),
    ("PHOTO_SHORT", 320),
    // The largest picture of a mark.
    ("MARK_WIDTH", 384),
    ("MARK_HEIGHT", 128),
    // A tile's look in 32 bits: the marks of the top left, top right, bottom
    // left and bottom right corners from the lowest bit up, the outline, and
    // the opacity in percent.
    ("LOOK_CORNER_BITS", 6),
    ("LOOK_FRAME_BIT", 24),
    ("LOOK_OPACITY_BIT", 25),
];
