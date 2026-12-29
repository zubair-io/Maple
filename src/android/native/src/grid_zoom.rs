//! C entry points for pinch to zoom on [`super::AndroidGrid`] (#6876). The
//! host passes the fingers in and calls `advance` once a frame.

use super::abi::grid;
use crate::guarded;
use std::ffi::c_void;

fn or_none(id: Option<u32>) -> i32 {
    id.and_then(|id| i32::try_from(id).ok()).unwrap_or(-1)
}

/// False when there is no photo to zoom.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_pinch_begin(
    handle: *mut c_void,
    x: f32,
    y: f32,
) -> bool {
    guarded(false, || Ok(grid(handle)?.model.pinch_begin(x, y)))
}

/// `time` is in seconds.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_pinch_move(
    handle: *mut c_void,
    x: f32,
    y: f32,
    scale: f32,
    time: f64,
) {
    guarded((), || {
        grid(handle)?.model.pinch_move(x, y, scale, time);
        Ok(())
    });
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_pinch_end(handle: *mut c_void, time: f64) {
    guarded((), || {
        grid(handle)?.model.pinch_end(time);
        Ok(())
    });
}

/// Moves the zoom on; returns whether it is still moving.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_advance(handle: *mut c_void, seconds: f32) -> bool {
    guarded(false, || Ok(grid(handle)?.model.advance(seconds)))
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_scroll(handle: *mut c_void) -> f32 {
    guarded(0.0, || Ok(grid(handle)?.scroll()))
}

/// Settles without a bounce, for a reader who turned animations off.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_calm(handle: *mut c_void, is_calm: bool) {
    guarded((), || {
        grid(handle)?.model.set_calm(is_calm);
        Ok(())
    });
}

/// 0 for whole photos, a negative number for the host's own columns, or else
/// the columns across.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_zoom(handle: *mut c_void) -> f32 {
    guarded(-1.0, || Ok(grid(handle)?.model.zoom()))
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_zoom(handle: *mut c_void, zoom: f32) {
    guarded((), || {
        grid(handle)?.model.set_zoom(zoom);
        Ok(())
    });
}

/// The width over the height of a photo, as soon as it is known.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_aspect(handle: *mut c_void, id: u32, aspect: f32) {
    guarded((), || {
        grid(handle)?.model.set_aspect(id, aspect);
        Ok(())
    });
}

/// The longest edge, in pixels, of a whole photo.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_whole_side(handle: *mut c_void) -> u32 {
    guarded(0, || Ok(grid(handle)?.model.whole_shape().side))
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_next_whole_request(handle: *mut c_void) -> i32 {
    guarded(-1, || Ok(or_none(grid(handle)?.model.next_whole_request())))
}

/// Ask until -1 before `maple_android_grid_next_whole_request`.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_next_whole_dropped(handle: *mut c_void) -> i32 {
    guarded(-1, || Ok(or_none(grid(handle)?.model.next_whole_dropped())))
}

/// The load takes long and leaves its place to the next photo.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_wait_whole(handle: *mut c_void, id: u32) {
    guarded((), || {
        grid(handle)?.model.wait_whole(id);
        Ok(())
    });
}

/// `width` × `height` RGBA8, or with `is_sharp` false a quick stand-in.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_deliver_whole(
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
            grid.model.fail_whole(id);
            return Err("Whole photo of the wrong size".into());
        }
        let pixels = std::slice::from_raw_parts(rgba, len);
        let shape = grid.model.whole_shape();
        Ok(
            match grid.model.deliver_whole(id, width, height, is_sharp) {
                Some(whole) => grid.renderer.upload_whole(
                    &grid.ctx.device,
                    &grid.ctx.queue,
                    shape,
                    whole,
                    pixels,
                ),
                None => false,
            },
        )
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_fail_whole(handle: *mut c_void, id: u32) {
    guarded((), || {
        grid(handle)?.model.fail_whole(id);
        Ok(())
    });
}
