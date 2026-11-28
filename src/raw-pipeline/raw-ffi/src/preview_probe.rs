//! What an embedded-preview extraction will decode, from headers alone (#6206):
//! the server reserves memory from this before it runs the extraction.
use crate::error::{catch_panic_rc, set_last_error};
use crate::thumbnail::{pageable_len, reads_whole_file};
use raw_core::paged_file::PagedFile;
use raw_core::preview_probe::{probe_embedded_preview, PreviewProbe};
use rawler::rawsource::RawSource;
use std::ffi::{c_char, CStr};
use std::fs::File;

const READ_ERROR: i32 = 6;
const CANNOT_TELL: i32 = 7;

fn probe_file(path: &std::path::Path) -> Result<Option<PreviewProbe>, i32> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if reads_whole_file(&ext) {
        return Ok(None);
    }
    let file = File::open(path).map_err(|e| {
        set_last_error(format!("raw read: {e}"));
        READ_ERROR
    })?;
    Ok(pageable_len(&file).and_then(|len| {
        let paged = PagedFile::header_only(file, len);
        probe_embedded_preview(RawSource::new_lazy(&paged), &ext)
    }))
}

/// The image an embedded-preview extraction will decode, read from the file's
/// headers without decoding any pixels: `out_values[0]` is its size in
/// RGB-equivalent pixels and `out_values[1]` the decode path that runs
/// (`DecodePath` as an integer, 1 to 5), which sets its cost per pixel.
///
/// Returns 0 with both outputs set; 7 when the headers cannot say (a decoder
/// whose preview choice is not mirrored, an unmeasured encoding, an unknown
/// body, an unreadable header), with both outputs zero; 1 for a null argument, 2 for a non-UTF-8 path, 6 for
/// an unreadable file.
///
/// # Safety
/// `raw_path` must be a NUL-terminated string; `out_values` must point to two
/// writable `u64`s that live for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn maple_embedded_preview_probe(
    raw_path: *const c_char,
    out_values: *mut u64,
) -> i32 {
    catch_panic_rc("maple_embedded_preview_probe", || {
        if raw_path.is_null() || out_values.is_null() {
            set_last_error("null pointer argument".into());
            return 1;
        }
        out_values.write(0);
        out_values.add(1).write(0);
        let path = match CStr::from_ptr(raw_path).to_str() {
            Ok(path) => std::path::PathBuf::from(path),
            Err(e) => {
                set_last_error(format!("raw_path not UTF-8: {e}"));
                return 2;
            }
        };
        match probe_file(&path) {
            Err(rc) => rc,
            Ok(None) => CANNOT_TELL,
            Ok(Some(probe)) => {
                out_values.write(probe.pixels);
                out_values.add(1).write(probe.path as u64);
                0
            }
        }
    })
}

#[cfg(test)]
#[path = "preview_probe_tests.rs"]
mod tests;
