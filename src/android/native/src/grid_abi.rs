//! C entry points for [`crate::grid::AndroidGrid`]; the JNI side is `grid_bridge.cpp`.

use crate::grid::AndroidGrid;
use crate::guarded;
use maple_surfaces::layout::Spacing;
use std::{ffi::c_void, ptr, rc::Rc};

pub(super) unsafe fn grid<'a>(handle: *mut c_void) -> Result<&'a mut AndroidGrid, String> {
    handle
        .cast::<AndroidGrid>()
        .as_mut()
        .ok_or_else(|| "Closed grid".to_owned())
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_new(
    context: *mut c_void,
    window: *mut c_void,
    screen_width: f32,
    screen_height: f32,
) -> *mut c_void {
    guarded(ptr::null_mut(), || {
        let context = context
            .cast::<Rc<raw_gpu::GpuContext>>()
            .as_ref()
            .ok_or("Closed renderer")?;
        let window = ptr::NonNull::new(window).ok_or("Missing Android window")?;
        let grid = AndroidGrid::new(Rc::clone(context), window, screen_width, screen_height)?;
        Ok(Box::into_raw(Box::new(grid)).cast())
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_free(handle: *mut c_void) {
    if !handle.is_null() {
        guarded((), || {
            drop(Box::from_raw(handle.cast::<AndroidGrid>()));
            Ok(())
        });
    }
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_detach(handle: *mut c_void) {
    guarded((), || {
        grid(handle)?.detach();
        Ok(())
    });
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_attach(
    handle: *mut c_void,
    window: *mut c_void,
) -> i32 {
    guarded(-1, || {
        let window = ptr::NonNull::new(window).ok_or("Missing Android window")?;
        grid(handle)?.attach(window)?;
        Ok(0)
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_reload(handle: *mut c_void, id: u32) {
    guarded((), || {
        grid(handle)?.reload(id);
        Ok(())
    });
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_cell(handle: *mut c_void) -> u32 {
    guarded(0, || Ok(grid(handle)?.cell()))
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_resize(
    handle: *mut c_void,
    width: f32,
    height: f32,
    density: f32,
) -> i32 {
    guarded(-1, || {
        grid(handle)?.resize(width, height, density);
        Ok(0)
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_items(
    handle: *mut c_void,
    folders: u32,
    photos: u32,
) -> i32 {
    guarded(-1, || {
        grid(handle)?.set_items(folders, photos);
        Ok(0)
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_bottom_inset(
    handle: *mut c_void,
    inset: f32,
) -> i32 {
    guarded(-1, || {
        grid(handle)?.set_bottom_inset(inset);
        Ok(0)
    })
}

/// `columns` 0 keeps the adaptive columns.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_spacing(
    handle: *mut c_void,
    columns: u32,
    gap: f32,
    padding: f32,
    radius: f32,
) -> i32 {
    guarded(-1, || {
        grid(handle)?.set_spacing(Spacing {
            columns: (columns > 0).then_some(columns),
            gap: gap.max(0.0),
            padding: padding.max(0.0),
            radius: radius.max(0.0),
        });
        Ok(0)
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_content_height(handle: *mut c_void) -> f32 {
    guarded(0.0, || Ok(grid(handle)?.content_height()))
}

/// Sets the scroll offset in dp and returns it after clamping.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_scroll(handle: *mut c_void, scroll: f32) -> f32 {
    guarded(0.0, || {
        let grid = grid(handle)?;
        grid.set_scroll(scroll);
        Ok(grid.scroll())
    })
}

/// Pulls the tiles past the top (negative) or the bottom (positive) edge by a
/// finger's travel in dp.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_set_pull(handle: *mut c_void, pull: f32) {
    guarded((), || {
        grid(handle)?.set_pull(pull);
        Ok(())
    });
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_next_request(handle: *mut c_void) -> i32 {
    guarded(-1, || {
        Ok(grid(handle)?
            .next_request()
            .and_then(|id| i32::try_from(id).ok())
            .unwrap_or(-1))
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_deliver(
    handle: *mut c_void,
    id: u32,
    rgba: *const u8,
    len: usize,
    is_final: bool,
) -> bool {
    guarded(false, || {
        if rgba.is_null() {
            return Err("Missing tile pixels".into());
        }
        let pixels = std::slice::from_raw_parts(rgba, len);
        Ok(grid(handle)?.deliver(id, pixels, is_final))
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_fail(handle: *mut c_void, id: u32) {
    guarded((), || {
        grid(handle)?.fail(id);
        Ok(())
    })
}

/// Selects the tile under a viewport point in dp; returns it or -1.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_click(handle: *mut c_void, x: f32, y: f32) -> i32 {
    guarded(-1, || {
        Ok(grid(handle)?
            .click(x, y)
            .and_then(|id| i32::try_from(id).ok())
            .unwrap_or(-1))
    })
}

/// 1 when it drew, 0 when nothing changed, -1 on error.
#[no_mangle]
pub unsafe extern "C" fn maple_android_grid_render(handle: *mut c_void) -> i32 {
    guarded(-1, || Ok(i32::from(grid(handle)?.render()?)))
}
