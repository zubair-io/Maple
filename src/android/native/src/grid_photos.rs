//! C entry points for the photos of [`super::AndroidGrid`]: where they are,
//! what is loaded and what shows on them.

use super::abi::grid;
use crate::guarded;
use maple_surfaces::marks::{Mark, TileLook};
use std::{ffi::c_void, slice};

pub(super) fn or_none(id: Option<u32>) -> i32 {
    id.and_then(|id| i32::try_from(id).ok()).unwrap_or(-1)
}

/// `rects` holds x, y, width and height in dp for each of `photos` photos.
/// `previous` is null for the same photos in other places, or else holds each
/// photo's index before or -1. Returns false when the rects can't be drawn.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_arrange(
    handle: *mut c_void,
    rects: *const f32,
    photos: usize,
    height: f32,
    previous: *const i32,
) -> bool {
    guarded(false, || {
        if rects.is_null() && photos > 0 {
            return Err("Missing photo places".into());
        }
        let rects = if photos == 0 {
            &[]
        } else {
            slice::from_raw_parts(rects, photos * 4)
        };
        let previous = (!previous.is_null()).then(|| slice::from_raw_parts(previous, photos));
        Ok(grid(handle)?.arrange(rects, height, previous))
    })
}

/// The photo at a viewport point in dp, or -1.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_hit(handle: *mut c_void, x: f32, y: f32) -> i32 {
    guarded(-1, || Ok(or_none(grid(handle)?.model.hit(x, y))))
}

/// Writes x, y, width and height of a photo in dp from the top of the
/// content.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_rect(
    handle: *mut c_void,
    id: u32,
    rect: *mut f32,
) -> bool {
    guarded(false, || {
        let found = grid(handle)?.model.rect(id);
        if let (Some(found), false) = (found, rect.is_null()) {
            let values = [found.x, found.y, found.width, found.height];
            slice::from_raw_parts_mut(rect, 4).copy_from_slice(&values);
        }
        Ok(found.is_some())
    })
}

/// The photos on screen: the first in the upper half, the one after the last
/// in the lower.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_shown(handle: *mut c_void) -> u64 {
    guarded(0, || {
        let shown = grid(handle)?.model.shown_items();
        Ok(u64::from(shown.start) << 32 | u64::from(shown.end))
    })
}

/// Photos on screen that are still without their picture.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_missing(handle: *mut c_void) -> u32 {
    guarded(0, || Ok(grid(handle)?.model.missing()))
}

/// Whether the photos rest where the host put them.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_is_placed(handle: *mut c_void) -> bool {
    guarded(false, || Ok(grid(handle)?.model.is_placed()))
}

/// Looks as [`TileLook::from_bits`] takes them.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_looks(
    handle: *mut c_void,
    ids: *const u32,
    looks: *const u32,
    count: usize,
) {
    guarded((), || {
        if count == 0 || ids.is_null() || looks.is_null() {
            return Ok(());
        }
        let model = &mut grid(handle)?.model;
        let ids = slice::from_raw_parts(ids, count);
        let looks = slice::from_raw_parts(looks, count);
        for (id, look) in ids.iter().zip(looks) {
            model.set_look(*id, TileLook::from_bits(*look));
        }
        Ok(())
    });
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_frame_inset(handle: *mut c_void, inset: f32) {
    guarded((), || {
        grid(handle)?.model.set_frame_inset(inset);
        Ok(())
    });
}

/// The picture of mark `number`, from 1: premultiplied RGBA8.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_mark(
    handle: *mut c_void,
    number: u32,
    width: u32,
    height: u32,
    rgba: *const u8,
    len: usize,
) -> bool {
    guarded(false, || {
        if rgba.is_null() {
            return Err("Missing mark pixels".into());
        }
        let pixels = slice::from_raw_parts(rgba, len);
        Ok(grid(handle)?.set_mark(number, Mark { width, height }, pixels))
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_next_request(handle: *mut c_void) -> i32 {
    guarded(-1, || Ok(or_none(grid(handle)?.next_request())))
}

/// A photo whose load can stop, or -1. Ask until -1 before
/// `maple_android_grid_next_request`.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_next_dropped(handle: *mut c_void) -> i32 {
    guarded(-1, || Ok(or_none(grid(handle)?.model.next_dropped())))
}

/// `width` × `height` RGBA8 of the whole photo, no larger than 480 × 320
/// either way up. One that isn't sharp stands in for one still to come.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_deliver(
    handle: *mut c_void,
    id: u32,
    width: u32,
    height: u32,
    rgba: *const u8,
    len: usize,
    is_sharp: bool,
) -> bool {
    guarded(false, || {
        let grid = grid(handle)?;
        if rgba.is_null() || len != width as usize * height as usize * 4 {
            grid.model.fail(id);
            return Err("Tile of the wrong size".into());
        }
        let pixels = slice::from_raw_parts(rgba, len);
        Ok(grid.deliver(id, (width, height), pixels, is_sharp))
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_fail(handle: *mut c_void, id: u32) {
    guarded((), || {
        grid(handle)?.model.fail(id);
        Ok(())
    });
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_reload(handle: *mut c_void, id: u32) {
    guarded((), || {
        grid(handle)?.model.reload(id);
        Ok(())
    });
}

/// The photos' files may have changed while the grid was off screen; each is
/// asked for again and keeps its picture until the new one is delivered.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_recheck(handle: *mut c_void) {
    guarded((), || {
        grid(handle)?.model.recheck();
        Ok(())
    });
}
