//! Reads an original through the caller's descriptor (#6964), so a cold photo costs the bytes it
//! needs instead of a private copy of the whole file.
use crate::{
    guarded, native_detail::PatchView, preview::is_raw, text, transfer, transfer::Original,
};
use raw_core::{paged_file::PagedFile, raw_dimensions};
use rawler::rawsource::RawSource;
use std::{
    ffi::{c_char, c_void},
    ptr,
};

/// An X3F preview is found by scanning the container, so paging it would only add a read.
fn reads_whole_file(extension: &str) -> bool {
    extension == "x3f"
}

/// The camera's preview of an unedited RAW, upright sRGB within `edge`; `None` when the photo has
/// to be developed instead.
pub fn embedded_preview(
    original: &Original,
    extension: &str,
    xml: &str,
    edge: u32,
) -> Result<Option<image::RgbImage>, String> {
    if !is_raw(extension) || transfer::needs_develop(xml)? {
        return Ok(None);
    }
    let preview = if reads_whole_file(extension) {
        let bytes = original.read()?;
        raw_core::preview::display_preview_from(
            RawSource::new_from_borrowed_slice(&bytes),
            extension,
            edge,
        )
    } else {
        let paged = PagedFile::new(original.reader(), original.length());
        raw_core::preview::display_preview_from(RawSource::new_lazy(&paged), extension, edge)
    };
    match preview {
        Ok(preview) => Ok(Some(preview)),
        Err(raw_core::Error::Preview(_)) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub fn dimensions(original: &Original, extension: &str) -> Result<[u32; 2], String> {
    if !is_raw(extension) {
        return crate::native_detail::raster_dimensions(std::io::BufReader::new(original.reader()));
    }
    let paged = PagedFile::header_only(original.reader(), original.length());
    let source = RawSource::new_lazy(&paged).with_path(format!("rawfile.{extension}"));
    let dimensions = raw_dimensions::from_source(&source);
    match source.failure() {
        Some(failure) => Err(failure.to_string()),
        None => dimensions.map_err(|error| error.to_string()),
    }
}

/// Null without an error message when the photo has no usable preview.
#[no_mangle]
pub unsafe extern "C" fn maple_android_embedded_preview(
    fd: i32,
    extension: *const c_char,
    xml: *const c_char,
    edge: u32,
) -> *mut PatchView {
    guarded(ptr::null_mut(), || {
        crate::clear_error();
        let original = Original::borrow(fd)?;
        Ok(
            embedded_preview(&original, text(extension)?, text(xml)?, edge)?
                .map_or(ptr::null_mut(), |preview| {
                    PatchView::leak(preview.width(), preview.height(), 0, preview.into_raw())
                }),
        )
    })
}

/// Encodes an opaque RGBA image as the folder's shared thumbnail or preview.
#[no_mangle]
pub unsafe extern "C" fn maple_android_encode_derivative(
    rgba: *const u8,
    width: u32,
    height: u32,
    stride: usize,
    destination: *const c_char,
    preview: bool,
) -> i32 {
    guarded(-1, || {
        let row = (width as usize).checked_mul(4).ok_or("Invalid bitmap")?;
        let length = stride
            .checked_mul(height as usize)
            .ok_or("Invalid bitmap")?;
        if rgba.is_null() || row == 0 || height == 0 || stride < row {
            return Err("Invalid bitmap".into());
        }
        let rgb = std::slice::from_raw_parts(rgba, length)
            .chunks_exact(stride)
            .flat_map(|line| line[..row].chunks_exact(4))
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect::<Vec<u8>>();
        transfer::write_derivative(text(destination)?, width, height, &rgb, preview)?;
        Ok(0)
    })
}

/// The display pixels of a shared AVIF, for a system that can't decode one itself.
#[no_mangle]
pub extern "C" fn maple_android_decode_avif(fd: i32, edge: u32) -> *mut PatchView {
    guarded(ptr::null_mut(), || {
        let image = transfer::decode_avif(fd, edge)?;
        Ok(PatchView::leak_channels(
            image.width,
            image.height,
            0,
            u32::from(image.channels),
            image.data,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_native_dimensions_at(
    fd: i32,
    extension: *const c_char,
) -> u64 {
    guarded(0, || {
        let original = Original::borrow(fd)?;
        crate::native_detail::packed_dimensions(dimensions(
            &original,
            &text(extension)?.to_ascii_lowercase(),
        )?)
    })
}

#[no_mangle]
pub unsafe extern "C" fn maple_android_open_at(
    context: *mut c_void,
    fd: i32,
    extension: *const c_char,
    xml: *const c_char,
    edge: u32,
) -> *mut c_void {
    guarded(ptr::null_mut(), || {
        let bytes = Original::borrow(fd)?.read()?;
        crate::open_session(context, bytes, text(extension)?, text(xml)?, edge)
    })
}

#[cfg(test)]
#[path = "in_place_tests.rs"]
mod tests;
