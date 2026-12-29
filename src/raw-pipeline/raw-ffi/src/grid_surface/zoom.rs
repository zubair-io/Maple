//! Pinch to zoom on the photo grid (#6876): the fingers go in, and the grid
//! decides where every photo is until it rests at a level again.
//!
//! The host stops its own scrolling when the fingers come down, calls
//! `maple_grid_advance` once per display refresh before the one
//! `maple_grid_render` of that refresh, and takes the grid's scroll offset
//! and height over whenever `maple_grid_take_moved` says so.

use super::{with_grid, MapleGrid};
use crate::error::{catch_panic_rc, set_last_error};

/// Two fingers came down around a point of the viewport (points). Returns
/// false when there is no photo to zoom.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_pinch_begin(grid: *mut MapleGrid, x: f32, y: f32) -> bool {
    with_grid("grid_pinch_begin", grid, false, |grid| {
        grid.model.pinch_begin(x, y)
    })
}

/// The fingers' middle (points) and how far apart they are against the start.
/// `time` is in seconds, on any clock that runs evenly.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_pinch_move(
    grid: *mut MapleGrid,
    x: f32,
    y: f32,
    scale: f32,
    time: f64,
) {
    with_grid("grid_pinch_move", grid, (), |grid| {
        grid.model.pinch_move(x, y, scale, time);
    });
}

/// The fingers let go or the touch was taken away. The grid is at its new
/// level at once and the photos catch up, so scrolling can go on.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_pinch_end(grid: *mut MapleGrid, time: f64) {
    with_grid("grid_pinch_end", grid, (), |grid| {
        grid.model.pinch_end(time);
    });
}

/// One level larger (`by` -1) or smaller (`by` 1), for a key or a button.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_zoom_step(grid: *mut MapleGrid, by: i32) {
    with_grid("grid_zoom_step", grid, (), |grid| grid.model.zoom_step(by));
}

/// Moves the zoom on by `seconds`; returns whether it is still moving.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_advance(grid: *mut MapleGrid, seconds: f32) -> bool {
    with_grid("grid_advance", grid, false, |grid| {
        grid.model.advance(seconds)
    })
}

/// Whether the photos are away from where they rest.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_is_zooming(grid: *mut MapleGrid) -> bool {
    with_grid("grid_is_zooming", grid, false, |grid| {
        grid.model.is_zooming()
    })
}

/// True once after the grid changed its own scroll offset or height.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_take_moved(grid: *mut MapleGrid) -> bool {
    with_grid("grid_take_moved", grid, false, |grid| {
        grid.model.take_moved()
    })
}

/// The scroll offset (points) at which to draw what the host shows above the
/// grid while it zooms; at rest, the grid's own offset.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_visual_scroll(grid: *mut MapleGrid) -> f32 {
    with_grid("grid_visual_scroll", grid, 0.0, |grid| {
        grid.model.visual_scroll()
    })
}

/// Where the grid is in points down from its first row, negative while a
/// header above it is in view. The host's scroller goes here after
/// `maple_grid_take_moved`.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_offset(grid: *mut MapleGrid) -> f32 {
    with_grid("grid_offset", grid, 0.0, |grid| grid.model.offset())
}

/// The height in points of a header that scrolls with the first row, so a
/// pinch near the top can end with it in view.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_top_inset(grid: *mut MapleGrid, inset: f32) {
    with_grid("grid_set_top_inset", grid, (), |grid| {
        grid.model.set_top_inset(inset);
    });
}

/// Settles without overshooting, for a reader who asked for less motion.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_calm(grid: *mut MapleGrid, is_calm: bool) {
    with_grid("grid_set_calm", grid, (), |grid| {
        grid.model.set_calm(is_calm);
    });
}

/// Goes to a level `maple_grid_zoom` returned before.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_zoom(grid: *mut MapleGrid, zoom: f32) {
    with_grid("grid_set_zoom", grid, (), |grid| grid.model.set_zoom(zoom));
}

/// The reader's level: 0 for whole photos, a negative number for the host's
/// own spacing, or else the columns across when the host fixes those and the
/// side of a square in points when it doesn't.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_zoom(grid: *mut MapleGrid) -> f32 {
    with_grid("grid_zoom", grid, -1.0, |grid| grid.model.zoom())
}

/// Columns at the level shown now, 1 for whole photos.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_columns(grid: *mut MapleGrid) -> u32 {
    with_grid("grid_columns", grid, 1, |grid| grid.model.columns())
}

/// The width over the height of the photo `id`, as soon as it is known.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_aspect(grid: *mut MapleGrid, id: u32, aspect: f32) {
    with_grid("grid_set_aspect", grid, (), |grid| {
        grid.model.set_aspect(id, aspect);
    });
}

/// The square, in pixels, that photos for `maple_grid_deliver_whole` must fit.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_whole_side(grid: *mut MapleGrid) -> u32 {
    with_grid("grid_whole_side", grid, 0, |grid| {
        grid.model.whole_shape().side
    })
}

/// The next photo to load whole and large, or -1. Ends in
/// `maple_grid_deliver_whole` or `maple_grid_fail_whole`.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_next_whole_request(grid: *mut MapleGrid) -> i32 {
    with_grid("grid_next_whole_request", grid, -1, |grid| {
        grid.model.next_whole_request().map_or(-1, |id| id as i32)
    })
}

/// The next whole photo nobody waits for any more, or -1. The host stops its
/// load; ask until -1 before `maple_grid_next_whole_request`.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_next_whole_dropped(grid: *mut MapleGrid) -> i32 {
    with_grid("grid_next_whole_dropped", grid, -1, |grid| {
        grid.model.next_whole_dropped().map_or(-1, |id| id as i32)
    })
}

/// The whole photo `id` as `width` × `height` RGBA8, or with `is_sharp`
/// false a quick stand-in until the sharp one comes. Returns 1 when it was
/// kept, 0 when no longer needed, -1 for a wrong size, 99 for a contained
/// panic.
///
/// # Safety
/// `grid` is null or a live grid; `rgba` points at `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_deliver_whole(
    grid: *mut MapleGrid,
    id: u32,
    width: u32,
    height: u32,
    rgba: *const u8,
    len: usize,
    is_sharp: bool,
) -> i32 {
    let Some(grid) = grid.as_mut() else {
        return 0;
    };
    catch_panic_rc("grid_deliver_whole", || {
        let shape = grid.model.whole_shape();
        let is_whole = len == width as usize * height as usize * 4 && shape.fits(width, height);
        if rgba.is_null() || !is_whole {
            grid.model.fail_whole(id);
            set_last_error(format!(
                "grid_deliver_whole: {width} x {height} in {len} bytes"
            ));
            return -1;
        }
        let pixels = std::slice::from_raw_parts(rgba, len);
        match grid.model.deliver_whole(id, width, height, is_sharp) {
            Some(whole) => {
                let (device, queue) = (&grid.device, &grid.queue);
                i32::from(
                    grid.renderer
                        .upload_whole(device, queue, shape, whole, pixels),
                )
            }
            None => 0,
        }
    })
}

/// The load for the whole photo `id` takes long and leaves its place to the
/// next one.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_wait_whole(grid: *mut MapleGrid, id: u32) {
    with_grid("grid_wait_whole", grid, (), |grid| {
        grid.model.wait_whole(id);
    });
}

/// Loading the whole photo `id` failed; its tile stays in its place.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_fail_whole(grid: *mut MapleGrid, id: u32) {
    with_grid("grid_fail_whole", grid, (), |grid| {
        grid.model.fail_whole(id);
    });
}
