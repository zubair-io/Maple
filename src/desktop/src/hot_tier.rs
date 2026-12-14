//! Grid thumbnails through `maple-browse`'s packed hot tier: a small JPEG per photo, decoded in well under a millisecond on a warm open.
use std::{
    path::Path,
    sync::{Mutex, PoisonError},
    time::UNIX_EPOCH,
};

use image::RgbImage;
use maple_browse::thumb_pack::{ThumbKey, ThumbPack};

use crate::{
    library::Photo,
    pixels::{self, Pixels},
};

const JPEG_QUALITY: u8 = 85;
const VARIANT: &str = "desktop-grid-480";

fn modified_ns(path: &Path) -> Option<i128> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    i128::try_from(modified.duration_since(UNIX_EPOCH).ok()?.as_nanos()).ok()
}

fn key(photo: &Photo) -> String {
    ThumbKey {
        path: &photo.path.to_string_lossy(),
        modified_ns: i128::try_from(photo.modified_ns).unwrap_or(i128::MAX),
        size: photo.size,
        sidecar_modified_ns: modified_ns(&photo.path.with_extension("xmp")),
        variant: VARIANT,
    }
    .to_string()
}

fn decode(jpeg: &[u8]) -> Option<RgbImage> {
    image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
        .ok()
        .map(|decoded| decoded.into_rgb8())
}

/// A pack miss renders from the original and stores the result; a pack that can't be written still shows the tile.
pub fn thumbnail(photo: &Photo, pack: Option<&Mutex<ThumbPack>>) -> Result<Pixels, String> {
    let Some(pack) = pack else {
        return pixels::produce(photo, pixels::THUMB_EDGE);
    };
    let key = key(photo);
    let packed = pack
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key);
    if let Some(rgb) = packed.as_deref().and_then(decode) {
        return Ok(pixels::gpu_ready(rgb));
    }
    let rgb = pixels::upright_rgb(photo, pixels::THUMB_EDGE)?;
    if let Ok(jpeg) = raw_core::jpeg::encode(rgb.width(), rgb.height(), rgb.as_raw(), JPEG_QUALITY)
    {
        let _ = pack
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .put(&key, &jpeg);
    }
    Ok(pixels::gpu_ready(rgb))
}
