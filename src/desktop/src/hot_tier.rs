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
    library::{MediaKind, Photo},
    pixels::{self, Pixels},
    shared_thumbs::{self, Inputs},
};

const JPEG_QUALITY: u8 = 85;
// Earlier names held 480 px tiles, some of them the camera's rendering of an edited photo.
const VARIANT: &str = "desktop-grid-512";
pub(crate) static DEVELOPING: Mutex<()> = Mutex::new(());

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

/// A pack miss reads the shared thumbnail, else renders from the original and publishes it;
/// a pack or a folder that can't be written still shows the tile.
pub fn thumbnail(photo: &Photo, pack: Option<&Mutex<ThumbPack>>) -> Result<Pixels, String> {
    let key = key(photo);
    let packed = pack.and_then(|pack| {
        pack.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
    });
    if let Some(rgb) = packed.as_deref().and_then(decode) {
        return Ok(pixels::gpu_ready(rgb));
    }
    let inputs = Inputs::of(photo);
    let shared = shared_thumbs::read_fresh(photo, inputs);
    let publishes = shared.is_none();
    let (rgb, keeps) = match shared {
        Some(rgb) => (rgb, true),
        None => rendered(photo)?,
    };
    if keeps {
        if let Some((pack, jpeg)) = pack
            .zip(raw_core::jpeg::encode(rgb.width(), rgb.height(), rgb.as_raw(), JPEG_QUALITY).ok())
        {
            let _ = pack
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .put(&key, &jpeg);
        }
        if publishes {
            shared_thumbs::publish(photo, inputs, &rgb);
        }
    }
    Ok(pixels::gpu_ready(rgb))
}

/// A raster that carries a colour profile is read through the develop, which honours it;
/// the plain decode would hand its samples on as sRGB.
fn carries_profile(photo: &Photo) -> bool {
    photo.kind == MediaKind::Raster
        && std::fs::File::open(&photo.path)
            .and_then(|mut file| raw_core::raster_meta::read_sidecars_reader(&mut file))
            .is_ok_and(|found| found.icc.is_some())
}

/// An edited photo developed with its saved adjustments, else as the camera rendered it.
/// A develop that fails falls back to the camera's rendering, which is then not kept.
fn rendered(photo: &Photo) -> Result<(RgbImage, bool), String> {
    let edited = export::saved(photo).is_ok_and(|model| model.has_render_adjustments());
    if !edited && !carries_profile(photo) {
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
