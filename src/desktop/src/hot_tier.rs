//! Grid thumbnails through `maple-browse`'s packed hot tier: a small JPEG per photo, decoded in well under a millisecond on a warm open.
use std::{
    path::Path,
    sync::{Mutex, PoisonError},
    time::UNIX_EPOCH,
};

use image::RgbImage;
use maple_browse::thumb_pack::{ThumbKey, ThumbPack};

use crate::{
    edited_preview, export,
    library::Photo,
    pixels::{self, Pixels},
};

const JPEG_QUALITY: u8 = 85;
// Entries kept before edited photos were developed hold the camera's rendering under the
// earlier name, so the name moved on.
const VARIANT: &str = "desktop-grid-480-developed";
static DEVELOPING: Mutex<()> = Mutex::new(());

fn modified_ns(path: &Path) -> Option<i128> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    i128::try_from(modified.duration_since(UNIX_EPOCH).ok()?.as_nanos()).ok()
}

fn key(photo: &Photo) -> String {
    ThumbKey {
        path: &photo.path.to_string_lossy(),
        modified_ns: i128::try_from(photo.modified_ns).unwrap_or(i128::MAX),
        size: photo.size,
        sidecar_modified_ns: photo.sidecar_target().as_deref().and_then(modified_ns),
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
        return rendered(photo).map(|(rgb, _)| pixels::gpu_ready(rgb));
    };
    let key = key(photo);
    let packed = pack
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key);
    if let Some(rgb) = packed.as_deref().and_then(decode) {
        return Ok(pixels::gpu_ready(rgb));
    }
    let (rgb, keeps) = rendered(photo)?;
    if let Some(jpeg) = keeps
        .then(|| raw_core::jpeg::encode(rgb.width(), rgb.height(), rgb.as_raw(), JPEG_QUALITY))
        .and_then(Result::ok)
    {
        let _ = pack
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .put(&key, &jpeg);
    }
    Ok(pixels::gpu_ready(rgb))
}

/// An edited photo developed with its saved adjustments, else as the camera rendered it.
/// A develop that fails falls back to the camera's rendering, which is then not kept.
fn rendered(photo: &Photo) -> Result<(RgbImage, bool), String> {
    let edited = export::saved(photo).is_ok_and(|model| model.has_render_adjustments());
    if !edited {
        return pixels::upright_rgb(photo, pixels::THUMB_EDGE).map(|rgb| (rgb, true));
    }
    // Each develop holds a whole decoded RAW, so tile workers take turns.
    let turn = DEVELOPING.lock().unwrap_or_else(PoisonError::into_inner);
    let developed = edited_preview::developed(photo, pixels::THUMB_EDGE);
    drop(turn);
    match developed {
        Ok(rgb) => Ok((rgb, true)),
        Err(error) => {
            crate::diag::log(format!(
                "thumbnail: {}: develop failed: {error}",
                photo.name
            ));
            pixels::upright_rgb(photo, pixels::THUMB_EDGE).map(|rgb| (rgb, false))
        }
    }
}
