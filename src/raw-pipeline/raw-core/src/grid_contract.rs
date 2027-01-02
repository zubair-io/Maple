//! What the shared photo grid (`maple-surfaces`) and its hosts agree on, in
//! the hosts' languages and the grid's shader through codegen.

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

/// What a tile's `kind` tells the grid's shader to draw.
pub const GRID_KINDS: &[(&str, u32)] = &[
    ("KIND_IMAGE", 0),
    ("KIND_LOADING", 1),
    ("KIND_FAILED", 2),
    // A photo from the texture of whole photos.
    ("KIND_WHOLE", 3),
    // Nothing but the background, over a layout that is fading out.
    ("KIND_GROUND", 4),
    // The outline of a checked photo, and nothing inside it.
    ("KIND_FRAME", 5),
    // One of the host's marks.
    ("KIND_MARK", 6),
    // A picture the host drew to scroll with the photos.
    ("KIND_LABEL", 7),
];
