//! Grid thumbnails: each photo's shared `.maple/thumbs` entry, else a render that becomes it.
use std::sync::{Mutex, PoisonError};

use image::RgbImage;

use crate::{
    edited_preview, export,
    library::{MediaKind, Photo},
    pixels::{self, Pixels},
    shared_thumbs::{self, Inputs},
};

pub(crate) static DEVELOPING: Mutex<()> = Mutex::new(());

/// A folder that can't be written still shows the tile.
pub fn thumbnail(photo: &Photo) -> Result<Pixels, String> {
    let inputs = Inputs::of(photo);
    if let Some(rgb) = shared_thumbs::read_fresh(photo, inputs) {
        return Ok(pixels::gpu_ready(rgb));
    }
    let (rgb, keeps) = rendered(photo)?;
    if keeps {
        shared_thumbs::publish(photo, inputs, &rgb);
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
