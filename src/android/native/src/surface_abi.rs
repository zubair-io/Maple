//! The editor canvas's SurfaceView: attach, render and output primaries.

use crate::{guarded, preview::Session};
use std::ffi::c_void;

#[cfg(target_os = "android")]
#[no_mangle]
pub unsafe extern "C" fn maple_android_surface(
    handle: *mut c_void,
    window: *mut c_void,
    width: u32,
    height: u32,
    wide_color: bool,
) -> i32 {
    guarded(-1, || {
        let session = handle.cast::<Session>().as_mut().ok_or("Closed editor")?;
        // Drop the old surface before JNI releases its ANativeWindow reference.
        session.surface = None;
        session.surface_shown = false;
        if let Some(window) = std::ptr::NonNull::new(window) {
            session.surface = Some(raw_gpu::AndroidPresentSurface::new(
                &session.ctx,
                window,
                width,
                height,
                wide_color,
            )?);
            session.target_primaries = session.surface.as_ref().unwrap().target_primaries();
        }
        Ok(0)
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_output_primaries(handle: *mut c_void) -> u32 {
    guarded(0, || {
        Ok(handle
            .cast::<Session>()
            .as_ref()
            .ok_or("Closed editor")?
            .target_primaries)
    })
}

#[cfg(target_os = "android")]
#[no_mangle]
pub unsafe extern "C" fn maple_android_render(handle: *mut c_void, cancel: *const c_void) -> i32 {
    guarded(-1, || {
        let presented = handle
            .cast::<Session>()
            .as_mut()
            .ok_or("Closed editor")?
            .render(crate::cancellation::token(cancel)?)?;
        Ok(if presented { 0 } else { 1 })
    })
}
