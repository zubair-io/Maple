use crate::error::set_last_error;
use raw_core::view::auto_profile::{lut::ColorLut, MAX_LUT_SIZE};

/// Apply Richness in slider units [-100, 100] to encoded sRGB in place.
/// The Apple CPU fallback calls this on the blended film cube before
/// interpolation. Alpha is preserved and zero leaves the table untouched.
///
/// # Safety
/// `rgba` must exclusively address `rgba_len` readable and writable floats.
/// `rgba_len` counts floats, four per node. Invalid dimensions or alignment
/// return 1 before any write.
#[no_mangle]
pub unsafe extern "C" fn maple_apply_richness_rgba_f32(
    rgba: *mut f32,
    rgba_len: usize,
    richness: f32,
) -> i32 {
    crate::error::catch_panic_rc("maple_apply_richness_rgba_f32", || {
        if rgba.is_null()
            || !rgba.is_aligned()
            || rgba_len % 4 != 0
            || rgba_len > isize::MAX as usize / std::mem::size_of::<f32>()
        {
            set_last_error("invalid Richness RGBA buffer".into());
            return 1;
        }
        if richness == 0.0 {
            return 0;
        }
        for pixel in std::slice::from_raw_parts_mut(rgba, rgba_len).chunks_exact_mut(4) {
            let rgb = [pixel[0], pixel[1], pixel[2]];
            pixel[..3].copy_from_slice(&raw_core::view::richness::apply_pixel(rgb, richness));
        }
        0
    })
}

/// Applies the canonical display LUT in place, preserving alpha.
///
/// # Safety
/// `rgba` must address `rgba_len` writable floats and `lut` must address
/// `lut_len` readable floats for the duration of the call. The allocations
/// must be disjoint; dimensions and alignment are checked before access.
#[no_mangle]
pub unsafe extern "C" fn maple_apply_display_lut_rgba_f32(
    rgba: *mut f32,
    rgba_len: usize,
    lut: *const f32,
    lut_len: usize,
    size: u32,
) -> i32 {
    maple_apply_display_lut_richness_rgba_f32(rgba, rgba_len, lut, lut_len, size, 0.0)
}

/// Apply Auto and Richness in one pass to encoded sRGB, preserving alpha.
/// Hosts applying Auto here must pass zero Richness to the earlier encode.
///
/// # Safety
/// Buffer requirements match [`maple_apply_display_lut_rgba_f32`].
#[no_mangle]
pub unsafe extern "C" fn maple_apply_display_lut_richness_rgba_f32(
    rgba: *mut f32,
    rgba_len: usize,
    lut: *const f32,
    lut_len: usize,
    size: u32,
    richness: f32,
) -> i32 {
    crate::error::catch_panic_rc("maple_apply_display_lut_richness_rgba_f32", || {
        let size = size as usize;
        if rgba.is_null()
            || lut.is_null()
            || rgba_len % 4 != 0
            || rgba_len > isize::MAX as usize / std::mem::size_of::<f32>()
            || !(2..=MAX_LUT_SIZE).contains(&size)
            || lut_len != size * size * size * 3
        {
            set_last_error("invalid display LUT buffer or dimensions".into());
            return 1;
        }
        let rgba_start = rgba as usize;
        let lut_start = lut as usize;
        let rgba_end = rgba_start.checked_add(rgba_len * std::mem::size_of::<f32>());
        let lut_end = lut_start.checked_add(lut_len * std::mem::size_of::<f32>());
        let disjoint = match (rgba_end, lut_end) {
            (Some(a), Some(b)) => a <= lut_start || b <= rgba_start,
            _ => false,
        };
        if !disjoint
            || rgba_start % std::mem::align_of::<f32>() != 0
            || lut_start % std::mem::align_of::<f32>() != 0
        {
            set_last_error("display LUT buffers overlap or are unaligned".into());
            return 1;
        }
        let pixels = std::slice::from_raw_parts_mut(rgba, rgba_len);
        let grid = std::slice::from_raw_parts(lut, lut_len);
        for pixel in pixels.chunks_exact_mut(4) {
            let rgb = ColorLut::sample_grid(size, grid, [pixel[0], pixel[1], pixel[2]]);
            pixel[..3].copy_from_slice(&raw_core::view::richness::apply_pixel(rgb, richness));
        }
        0
    })
}

#[cfg(test)]
#[path = "auto_profile_lut_apply_tests.rs"]
mod tests;
