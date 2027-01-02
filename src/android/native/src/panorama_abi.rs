//! C entry points for [`crate::panorama::Panorama`]; the JNI side is `panorama_bridge.cpp`.
//! The host keeps the handle open until every call on it has returned.
use crate::{
    cancellation, guarded,
    native_detail::PatchView,
    panorama::{Choices, Panorama},
    text,
};
use std::{
    ffi::{c_char, c_void},
    path::{Path, PathBuf},
    ptr,
};

unsafe fn panorama<'a>(handle: *const c_void) -> Result<&'a Panorama, String> {
    handle
        .cast::<Panorama>()
        .as_ref()
        .ok_or_else(|| "Closed panorama".to_owned())
}

/// `paths` is a JSON array of the frames' files, in merge order.
#[no_mangle]
pub unsafe extern "C" fn maple_android_panorama_new(paths: *const c_char) -> *mut c_void {
    guarded(ptr::null_mut(), || {
        let frames: Vec<PathBuf> =
            serde_json::from_str(text(paths)?).map_err(|error| error.to_string())?;
        Ok(Box::into_raw(Box::new(Panorama::new(frames))).cast())
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_panorama_free(handle: *mut c_void) {
    if !handle.is_null() {
        drop(Box::from_raw(handle.cast::<Panorama>()));
    }
}

/// The running job's stage in the high half and its thousandths done in the low half.
#[no_mangle]
pub unsafe extern "C" fn maple_android_panorama_progress(handle: *const c_void) -> u64 {
    guarded(0, || Ok(panorama(handle)?.reached()))
}

/// Writes about how wide and tall the merged panorama will be to `full`.
#[no_mangle]
pub unsafe extern "C" fn maple_android_panorama_preview(
    handle: *const c_void,
    drop_weak: bool,
    local_align: bool,
    strategy: u32,
    memory_limit: u64,
    cancel: *const c_void,
    full: *mut u32,
) -> *mut PatchView {
    guarded(ptr::null_mut(), || {
        let choices = Choices::new(drop_weak, local_align, strategy)?;
        let cancel = cancellation::token(cancel)?;
        let built = panorama(handle)?.preview(choices, memory_limit, &|| cancel.is_cancelled())?;
        if full.is_null() {
            return Err("Missing panorama size".to_owned());
        }
        full.write(built.full.0);
        full.add(1).write(built.full.1);
        Ok(built.leak())
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_panorama_merge(
    handle: *const c_void,
    drop_weak: bool,
    local_align: bool,
    strategy: u32,
    memory_limit: u64,
    cancel: *const c_void,
    destination: *const c_char,
) -> i32 {
    guarded(-1, || {
        let choices = Choices::new(drop_weak, local_align, strategy)?;
        let cancel = cancellation::token(cancel)?;
        let destination = Path::new(text(destination)?);
        panorama(handle)?.merge(choices, memory_limit, destination, &|| {
            cancel.is_cancelled()
        })?;
        Ok(0)
    })
}
