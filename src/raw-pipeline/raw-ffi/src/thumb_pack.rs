//! C ABI over `maple_browse::thumb_pack` (#6463): the per-device packed hot
//! thumbnail tier the Apple grid reads before `.maple/thumbs`.
//!
//! The handle is thread-safe: every call locks one mutex for a single read or
//! append from an open file, well under a millisecond.

use std::ffi::c_char;
use std::ffi::CStr;
use std::path::Path;
use std::sync::Mutex;

use maple_browse::thumb_pack::PackError;
use maple_browse::thumb_pack::PackLimits;
use maple_browse::thumb_pack::ThumbPack;

use crate::error::set_last_error;

const RC_NULL_ARGUMENT: i32 = 1;
const RC_NOT_UTF8: i32 = 2;
const RC_MISS: i32 = 4;
const RC_REJECTED: i32 = 5;
const RC_IO: i32 = 6;
const RC_NEED_LARGER_BUFFER: i32 = 100;

/// Opaque packed thumbnail store. Free with [`maple_thumb_pack_free`].
pub struct MapleThumbPack {
    pack: Mutex<ThumbPack>,
}

impl MapleThumbPack {
    fn with<T>(&self, work: impl FnOnce(&mut ThumbPack) -> T) -> T {
        let mut pack = self
            .pack
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        work(&mut pack)
    }
}

unsafe fn utf8<'a>(ptr: *const c_char, label: &str) -> Result<&'a str, i32> {
    CStr::from_ptr(ptr).to_str().map_err(|error| {
        set_last_error(format!("{label} not UTF-8: {error}"));
        RC_NOT_UTF8
    })
}

fn pack_error_rc(error: PackError) -> i32 {
    set_last_error(error.to_string());
    match error {
        PackError::Io(_) => RC_IO,
        PackError::KeyTooLong | PackError::PayloadTooLarge => RC_REJECTED,
    }
}

/// Opens (creating if needed) the pack in directory `dir`, at the default
/// limits (32 segments of 8 MB). Returns null on failure (`maple_last_error`).
///
/// # Safety
/// `dir` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn maple_thumb_pack_open(dir: *const c_char) -> *mut MapleThumbPack {
    crate::error::catch_panic("maple_thumb_pack_open", std::ptr::null_mut(), || {
        if dir.is_null() {
            set_last_error("null pointer argument".into());
            return std::ptr::null_mut();
        }
        let Ok(dir) = utf8(dir, "dir") else {
            return std::ptr::null_mut();
        };
        match ThumbPack::open(Path::new(dir), PackLimits::default()) {
            Ok(pack) => Box::into_raw(Box::new(MapleThumbPack {
                pack: Mutex::new(pack),
            })),
            Err(error) => {
                set_last_error(error.to_string());
                std::ptr::null_mut()
            }
        }
    })
}

/// Saves the index and closes the pack. Null is a no-op.
///
/// # Safety
/// `pack` must come from [`maple_thumb_pack_open`] and not be used again.
#[no_mangle]
pub unsafe extern "C" fn maple_thumb_pack_free(pack: *mut MapleThumbPack) {
    crate::error::catch_panic("maple_thumb_pack_free", (), || {
        if !pack.is_null() {
            drop(Box::from_raw(pack));
        }
    })
}

/// Copies the thumbnail stored under `key` into `out_buf`.
///
/// Returns 0 on a hit, 4 on a miss, 100 when `out_cap` is too small
/// (`*out_len` holds the size needed; the entry stays), 1 for a null
/// argument and 2 for a key that is not UTF-8.
///
/// # Safety
/// `pack` must be live, `key` NUL-terminated, `out_len` non-null, and a
/// non-null `out_buf` must hold `out_cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn maple_thumb_pack_get(
    pack: *const MapleThumbPack,
    key: *const c_char,
    out_buf: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> i32 {
    crate::error::catch_panic_rc("maple_thumb_pack_get", || {
        if pack.is_null() || key.is_null() || out_len.is_null() {
            set_last_error("null pointer argument".into());
            return RC_NULL_ARGUMENT;
        }
        let key = match utf8(key, "key") {
            Ok(key) => key,
            Err(rc) => return rc,
        };
        let Some(payload) = (*pack).with(|pack| pack.get(key)) else {
            return RC_MISS;
        };
        *out_len = payload.len();
        if out_buf.is_null() || out_cap < payload.len() {
            return RC_NEED_LARGER_BUFFER;
        }
        std::ptr::copy_nonoverlapping(payload.as_ptr(), out_buf, payload.len());
        0
    })
}

/// Stores `len` bytes at `bytes` under `key`, replacing an earlier entry.
///
/// Returns 0 on success, 1 for a null argument, 2 for a key that is not
/// UTF-8, 5 when the key or thumbnail is too large for the pack, 6 on an I/O
/// error.
///
/// # Safety
/// `pack` must be live, `key` NUL-terminated and `bytes` hold `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn maple_thumb_pack_put(
    pack: *const MapleThumbPack,
    key: *const c_char,
    bytes: *const u8,
    len: usize,
) -> i32 {
    crate::error::catch_panic_rc("maple_thumb_pack_put", || {
        if pack.is_null() || key.is_null() || bytes.is_null() {
            set_last_error("null pointer argument".into());
            return RC_NULL_ARGUMENT;
        }
        let key = match utf8(key, "key") {
            Ok(key) => key,
            Err(rc) => return rc,
        };
        let payload = std::slice::from_raw_parts(bytes, len);
        match (*pack).with(|pack| pack.put(key, payload)) {
            Ok(()) => 0,
            Err(error) => pack_error_rc(error),
        }
    })
}

/// Forgets `key`. Returns 0, 1/2 for a null or non-UTF-8 argument, or 6 on
/// I/O error.
///
/// # Safety
/// `pack` must be live and `key` NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn maple_thumb_pack_remove(
    pack: *const MapleThumbPack,
    key: *const c_char,
) -> i32 {
    crate::error::catch_panic_rc("maple_thumb_pack_remove", || {
        if pack.is_null() || key.is_null() {
            set_last_error("null pointer argument".into());
            return RC_NULL_ARGUMENT;
        }
        let key = match utf8(key, "key") {
            Ok(key) => key,
            Err(rc) => return rc,
        };
        match (*pack).with(|pack| pack.remove(key)) {
            Ok(()) => 0,
            Err(error) => pack_error_rc(error),
        }
    })
}

/// Writes the index snapshot, so the next open does not scan. Call it when
/// the app goes to the background. Returns 0, 1 for null, 6 on I/O error.
///
/// # Safety
/// `pack` must be live.
#[no_mangle]
pub unsafe extern "C" fn maple_thumb_pack_save_index(pack: *const MapleThumbPack) -> i32 {
    crate::error::catch_panic_rc("maple_thumb_pack_save_index", || {
        if pack.is_null() {
            set_last_error("null pointer argument".into());
            return RC_NULL_ARGUMENT;
        }
        match (*pack).with(ThumbPack::save_index) {
            Ok(()) => 0,
            Err(error) => pack_error_rc(error),
        }
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;

    use super::*;

    fn c(text: &str) -> CString {
        CString::new(text).unwrap()
    }

    #[test]
    fn put_get_remove_through_the_c_abi() {
        let dir = tempfile::tempdir().unwrap();
        let dir_c = c(dir.path().to_str().unwrap());
        let key = c("grid-512|1|2|-|/a.dng");
        let thumb = vec![7u8; 3_000];
        unsafe {
            let pack = maple_thumb_pack_open(dir_c.as_ptr());
            assert!(!pack.is_null());
            assert_eq!(
                maple_thumb_pack_put(pack, key.as_ptr(), thumb.as_ptr(), thumb.len()),
                0
            );

            let mut len = 0usize;
            let probe = maple_thumb_pack_get(pack, key.as_ptr(), std::ptr::null_mut(), 0, &mut len);
            assert_eq!(probe, RC_NEED_LARGER_BUFFER);
            assert_eq!(len, thumb.len());

            let mut out = vec![0u8; len];
            let hit =
                maple_thumb_pack_get(pack, key.as_ptr(), out.as_mut_ptr(), out.len(), &mut len);
            assert_eq!(hit, 0);
            assert_eq!(out, thumb);

            assert_eq!(maple_thumb_pack_save_index(pack), 0);
            assert_eq!(maple_thumb_pack_remove(pack, key.as_ptr()), 0);
            let miss =
                maple_thumb_pack_get(pack, key.as_ptr(), out.as_mut_ptr(), out.len(), &mut len);
            assert_eq!(miss, RC_MISS);
            maple_thumb_pack_free(pack);
        }
    }

    #[test]
    fn survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let dir_c = c(dir.path().to_str().unwrap());
        let key = c("k");
        unsafe {
            let pack = maple_thumb_pack_open(dir_c.as_ptr());
            assert_eq!(
                maple_thumb_pack_put(pack, key.as_ptr(), [1u8, 2, 3].as_ptr(), 3),
                0
            );
            maple_thumb_pack_free(pack);
            let pack = maple_thumb_pack_open(dir_c.as_ptr());
            let mut out = [0u8; 3];
            let mut len = 0usize;
            assert_eq!(
                maple_thumb_pack_get(pack, key.as_ptr(), out.as_mut_ptr(), 3, &mut len),
                0
            );
            assert_eq!(out, [1, 2, 3]);
            maple_thumb_pack_free(pack);
        }
    }

    #[test]
    fn rejects_null_and_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let dir_c = c(dir.path().to_str().unwrap());
        unsafe {
            assert!(maple_thumb_pack_open(std::ptr::null()).is_null());
            let pack = maple_thumb_pack_open(dir_c.as_ptr());
            let mut len = 0usize;
            let null_key =
                maple_thumb_pack_get(pack, std::ptr::null(), std::ptr::null_mut(), 0, &mut len);
            assert_eq!(null_key, RC_NULL_ARGUMENT);
            let big = vec![0u8; 4 * 1024 * 1024];
            assert_eq!(
                maple_thumb_pack_put(pack, c("big").as_ptr(), big.as_ptr(), big.len()),
                RC_REJECTED
            );
            maple_thumb_pack_free(pack);
            maple_thumb_pack_free(std::ptr::null_mut());
        }
    }
}
