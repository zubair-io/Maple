//! Grid and preview pixels from the Maple core: a RAW's embedded camera preview, read by
//! seeking, a develop when it has none, or a raster's full decode.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    num::NonZeroUsize,
    sync::Arc,
};

use raw_core::{
    pipeline::{render_develop_preview, RawInput},
    types::adjustment::AdjustmentModel,
};

use gpui::RenderImage;
use image::{DynamicImage, Frame, RgbImage, RgbaImage};
use rawler::rawsource::RawSource;

use crate::{
    gate::Gate,
    library::{MediaKind, Photo},
};

/// Full-size decodes (a 24 MP camera preview is ~72 MB of RGB, a RAW develop several
/// times that) run at most this many at a time, whatever the worker count, so a cold
/// folder open holds a bounded amount of decode memory.
static LARGE_DECODES: Gate = Gate::new(4);

/// Grid tiles are drawn at most ~240 logical px; 2x covers HiDPI.
pub const THUMB_EDGE: u32 = crate::shared_thumbs::LONG_EDGE_PX;

/// The Mac's display tier (#5432): Preview's still is made at the screen's resolution,
/// within the sizes worth holding, so a fitted photo is sharp on a HiDPI display.
pub fn display_tier(long_edge_px: f32) -> u32 {
    (long_edge_px.round().max(0.0) as u32).clamp(2048, 4096)
}

#[derive(Clone)]
pub struct Pixels {
    pub image: Arc<RenderImage>,
    pub width: u32,
    pub height: u32,
}

impl Pixels {
    pub fn bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

pub fn produce(photo: &Photo, long_edge: u32) -> Result<Pixels, String> {
    upright_rgb(photo, long_edge).map(gpu_ready)
}

pub fn upright_rgb(photo: &Photo, long_edge: u32) -> Result<RgbImage, String> {
    // An edited RAW still shows its camera preview until developed tiles land (#6471).
    match photo.kind {
        MediaKind::Raw => camera_preview(photo, long_edge).or_else(|preview_error| {
            developed(photo, long_edge)
                .map_err(|develop_error| format!("{preview_error}; develop: {develop_error}"))
        }),
        MediaKind::Raster => raster(photo, long_edge),
    }
}

fn extension(photo: &Photo) -> &str {
    photo
        .path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
}

/// JPEG and TIFF containers and X3F are read whole; every other RAW is paged so only its headers and preview are read.
fn reads_whole_file(extension: &str) -> bool {
    ["jpg", "jpeg", "tif", "tiff", "x3f"]
        .iter()
        .any(|whole| extension.eq_ignore_ascii_case(whole))
}

fn camera_preview(photo: &Photo, long_edge: u32) -> Result<RgbImage, String> {
    let _held = LARGE_DECODES.enter();
    let extension = extension(photo);
    let mut file = File::open(&photo.path).map_err(|error| error.to_string())?;
    let length = file
        .seek(SeekFrom::End(0))
        .ok()
        .and_then(|length| usize::try_from(length).ok())
        .and_then(NonZeroUsize::new)
        .filter(|_| !reads_whole_file(extension));
    let extracted = match length {
        Some(length) => {
            let paged = raw_core::paged_file::PagedFile::new(file, length);
            raw_core::preview::extract_embedded_preview_from(RawSource::new_lazy(&paged), extension)
        }
        None => {
            file.rewind().map_err(|error| error.to_string())?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)
                .map_err(|error| error.to_string())?;
            raw_core::preview::extract_embedded_preview(&bytes, extension)
        }
    };
    let (preview, orientation) = extracted.map_err(|error| error.to_string())?;
    let resized = raw_core::preview::resize_long_edge(preview, long_edge);
    let (width, height, upright) = raw_core::image::apply_orientation(
        resized.as_raw(),
        resized.width(),
        resized.height(),
        orientation,
    );
    RgbImage::from_raw(width, height, upright).ok_or_else(|| "malformed preview".to_owned())
}

/// An unedited develop through the sized chain, as the server renders a RAW whose
/// embedded preview is missing or unreadable.
fn developed(photo: &Photo, long_edge: u32) -> Result<RgbImage, String> {
    let _held = LARGE_DECODES.enter();
    let bytes = std::fs::read(&photo.path).map_err(|error| error.to_string())?;
    let extension = extension(photo);
    let raw =
        raw_core::decode::decode_bytes(&bytes, extension).map_err(|error| error.to_string())?;
    let (width, height, rgb) = render_develop_preview(
        &raw,
        &AdjustmentModel::default(),
        Some(RawInput::Bytes {
            bytes: &bytes,
            ext: extension,
        }),
        long_edge,
        false,
    )
    .map_err(|error| error.to_string())?;
    let developed =
        RgbImage::from_raw(width, height, rgb).ok_or_else(|| "malformed develop".to_owned())?;
    Ok(raw_core::preview::resize_long_edge(
        DynamicImage::ImageRgb8(developed),
        long_edge,
    ))
}

fn raster(photo: &Photo, long_edge: u32) -> Result<RgbImage, String> {
    let _held = LARGE_DECODES.enter();
    let bytes = std::fs::read(&photo.path).map_err(|error| error.to_string())?;
    let mut decoded = raw_core::raster::decode_raster(&bytes, Some(extension(photo)))
        .map_err(|error| error.to_string())?;
    decoded.auto_orient();
    let rgb = RgbImage::from_raw(decoded.width, decoded.height, decoded.to_rgb_bytes())
        .ok_or_else(|| "malformed raster".to_owned())?;
    Ok(raw_core::preview::resize_long_edge(
        DynamicImage::ImageRgb8(rgb),
        long_edge,
    ))
}

/// GPUI uploads BGRA.
pub fn gpu_ready(rgb: RgbImage) -> Pixels {
    let (width, height) = rgb.dimensions();
    let bgra: Vec<u8> = rgb
        .pixels()
        .flat_map(|pixel| [pixel[2], pixel[1], pixel[0], 255])
        .collect();
    let buffer = RgbaImage::from_raw(width, height, bgra).expect("sized from the source image");
    Pixels {
        image: Arc::new(RenderImage::new(vec![Frame::new(buffer)])),
        width,
        height,
    }
}

/// The whole photo, upright and at full size, kept while Preview zooms into it so each
/// settle crops instead of decoding again.
pub type FullImage = std::sync::Arc<std::sync::Mutex<Option<(std::path::PathBuf, Arc<RgbImage>)>>>;

/// The part of the photo on screen when zoomed in, at the size it is drawn: `region` is in
/// the photo's oriented pixels (`native`), `out` the largest size worth making. Errors
/// when the photo holds no more detail than the `shown_width` already on screen.
pub fn produce_region(
    (photo, edited): (&Photo, bool),
    full: &FullImage,
    region: (f64, f64, f64, f64),
    native: (f32, f32),
    out: (u32, u32),
    shown_width: u32,
) -> Result<Pixels, String> {
    let cached = full.lock().ok().and_then(|held| {
        held.as_ref()
            .filter(|(path, _)| *path == photo.path)
            .map(|(_, image)| image.clone())
    });
    let image = match cached {
        Some(image) => image,
        None => {
            let decoded = Arc::new(if edited {
                crate::edited_preview::developed(photo, u32::MAX)?
            } else {
                upright_rgb(photo, u32::MAX)?
            });
            if let Ok(mut held) = full.lock() {
                *held = Some((photo.path.clone(), decoded.clone()));
            }
            decoded
        }
    };
    if image.width() <= shown_width {
        return Err("no more detail than shown".to_owned());
    }
    let x_ratio = f64::from(image.width()) / f64::from(native.0).max(1.0);
    let y_ratio = f64::from(image.height()) / f64::from(native.1).max(1.0);
    let (x, y, width, height) = region;
    let scaled =
        |value: f64, ratio: f64, limit: u32| ((value * ratio).round().max(0.0) as u32).min(limit);
    let left = scaled(x, x_ratio, image.width().saturating_sub(1));
    let top = scaled(y, y_ratio, image.height().saturating_sub(1));
    let wide = scaled(width, x_ratio, image.width() - left).max(1);
    let high = scaled(height, y_ratio, image.height() - top).max(1);
    let cropped = image::imageops::crop_imm(image.as_ref(), left, top, wide, high).to_image();
    let sized = if wide > out.0 || high > out.1 {
        raw_core::preview::resize_long_edge(DynamicImage::ImageRgb8(cropped), out.0.max(out.1))
    } else {
        cropped
    };
    Ok(gpu_ready(sized))
}

#[cfg(test)]
mod tests {
    use super::display_tier;

    #[test]
    fn the_display_tier_follows_the_screen_within_its_bounds() {
        assert_eq!(display_tier(1440.0), 2048);
        assert_eq!(display_tier(2880.0), 2880);
        assert_eq!(display_tier(5120.0), 4096);
    }
}
