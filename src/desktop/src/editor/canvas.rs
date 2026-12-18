//! The one interface the editor draws through. A backend develops the photo for a
//! request and hands back frames GPUI can paint; how the pixels reach the window
//! (read back to the CPU, or on macOS a surface the window draws without a copy)
//! stays behind it.
use std::{path::Path, sync::Arc, time::Instant};

use gpui::RenderImage;
use raw_core::{
    pipeline::native_render_dims,
    stages::crop::CropPresentation,
    types::{adjustment::AdjustmentModel, Crop},
    RawImage,
};

use crate::library::{MediaKind, Photo};
use raw_core::view::auto_profile::AutoFitOutcome;

/// Smallest long edge a frame is developed at, so a tiny window still shows detail.
const MIN_EDGE: u32 = 256;

pub trait EditorCanvas: Send {
    /// Starts developing `request`. `Ok(false)` when `cancel` fired first: a newer
    /// request superseded it before it reached the GPU.
    fn submit(&mut self, request: &Request, cancel: &raw_gpu::CancelToken) -> Result<bool, String>;

    /// The newest frame that has finished since the last call; older finished
    /// frames are dropped (latest wins). With `wait`, blocks until a submitted
    /// frame finishes, returning `None` only when nothing is in flight.
    fn finished(&mut self, wait: bool) -> Result<Option<Frame>, String>;

    /// Gets ready for `request`'s drag ticks while the editor is idle, so the first
    /// tick does not wait for that work. Returns quickly when `cancel` fires.
    fn warm(&mut self, _request: &Request, _cancel: &raw_gpu::CancelToken) -> Result<(), String> {
        Ok(())
    }
}

/// A drag tick renders the fast phase; the refine phase follows once ticks stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub enum Phase {
    Fast,
    Refine,
}

impl Phase {
    /// The fast phase develops at half the viewport's long edge: a quarter of the
    /// pixels to develop, read back and upload while the slider moves.
    pub fn edge(self, viewport_edge: u32) -> u32 {
        match self {
            Self::Fast => (viewport_edge / 2).max(MIN_EDGE),
            Self::Refine => viewport_edge.max(MIN_EDGE),
        }
    }
}

#[derive(Clone)]
pub struct Request {
    pub model: AdjustmentModel,
    /// The canvas size in device pixels.
    pub viewport: (u32, u32),
    pub phase: Phase,
    /// Counts the editor's edits, so a frame says which edit it shows.
    pub generation: u64,
    pub issued: Instant,
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct FrameTimes {
    /// Encoding and submitting the develop chain and the copy into staging.
    pub submit_ms: f64,
    /// From submit until the staging buffer was mapped: GPU work plus the copy.
    pub ready_ms: f64,
    /// Copying the mapped rows out of the padded staging buffer.
    pub unpad_ms: f64,
}

/// How a frame's pixels reach the window.
#[derive(Clone)]
pub enum Pixels {
    /// Read back to the CPU and uploaded by GPUI.
    Image(Arc<RenderImage>),
    /// Drawn by the window straight from the develop chain's texture.
    #[cfg(target_os = "macos")]
    Surface(super::surface::Surface),
}

impl Pixels {
    pub fn image(&self) -> Option<&Arc<RenderImage>> {
        match self {
            Self::Image(image) => Some(image),
            #[cfg(target_os = "macos")]
            Self::Surface(_) => None,
        }
    }

    /// The image GPUI holds for this frame, to free once it is replaced.
    pub fn into_image(self) -> Option<Arc<RenderImage>> {
        match self {
            Self::Image(image) => Some(image),
            #[cfg(target_os = "macos")]
            Self::Surface(_) => None,
        }
    }
}

pub struct Frame {
    pub pixels: Pixels,
    pub size: (u32, u32),
    pub phase: Phase,
    /// The crop the frame pictures, which can trail the editor's: a frame is drawn by
    /// where its region sits in the current crop, never stretched to the new shape.
    pub crop: Crop,
    pub generation: u64,
    pub issued: Instant,
    pub times: FrameTimes,
    /// What the Auto profile's fit achieved for the session that developed the frame.
    pub auto_fit: Option<AutoFitOutcome>,
}

impl Frame {
    /// Wraps BGRA rows (GPUI's image byte order) for painting.
    pub fn from_bgra(
        bgra: Vec<u8>,
        size: (u32, u32),
        request: &Request,
        times: FrameTimes,
    ) -> Result<Self, String> {
        let buffer = image::RgbaImage::from_raw(size.0, size.1, bgra)
            .ok_or("Frame bytes do not match its size")?;
        Ok(Self {
            pixels: Pixels::Image(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))),
            size,
            phase: request.phase,
            crop: request.model.crop,
            generation: request.generation,
            issued: request.issued,
            times,
            auto_fit: None,
        })
    }
}

/// One photo's bytes and, for a RAW, its decode, read once per editor session.
pub struct Source {
    pub raw: Option<Arc<RawImage>>,
    pub bytes: Arc<Vec<u8>>,
    pub ext: String,
    /// The upright, uncropped size a full develop produces.
    pub display: (u32, u32),
}

impl Source {
    pub fn open(photo: &Photo) -> Result<Self, String> {
        Self::read(&photo.path, photo.kind)
    }

    pub fn read(path: &Path, kind: MediaKind) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("dng")
            .to_ascii_lowercase();
        let (raw, display) = match kind {
            MediaKind::Raw => {
                let raw = raw_core::decode::decode_bytes(&bytes, &ext)
                    .map_err(|error| error.to_string())?;
                let display = native_render_dims(&raw);
                (Some(Arc::new(raw)), display)
            }
            MediaKind::Raster => {
                let metadata = raw_core::raster::probe_raster_metadata(&bytes)
                    .map_err(|error| error.to_string())?;
                let orientation =
                    raw_core::image::ExifOrientation::from_u16(metadata.orientation.unwrap_or(1));
                let display = if orientation.swaps_wh() {
                    (metadata.height, metadata.width)
                } else {
                    (metadata.width, metadata.height)
                };
                (None, display)
            }
        };
        Ok(Self {
            raw,
            bytes: Arc::new(bytes),
            ext,
            display,
        })
    }

    /// The long edge to develop at so the cropped photo fits `viewport` (device
    /// pixels) exactly, without exceeding its native size: the canvas draws a sharp
    /// frame pixel for pixel, so a rounded-up edge would be cut or resampled.
    pub fn viewport_edge(&self, model: &AdjustmentModel, viewport: (u32, u32)) -> u32 {
        let (width, height) = self.display;
        let (crop_width, crop_height) = CropPresentation::new(&model.crop, width, height).dims;
        let fit = (viewport.0 as f32 / crop_width.max(1) as f32)
            .min(viewport.1 as f32 / crop_height.max(1) as f32)
            .min(1.0);
        let edge = (width.max(height) as f32 * fit).floor() as u32;
        edge.clamp(1, width.max(height).max(1))
    }

    /// `edge`, or the longest edge whose whole, uncropped develop is at most `pixels`.
    pub fn held_edge(&self, edge: u32, pixels: u64) -> u32 {
        let (width, height) = self.display;
        let whole = (f64::from(width) * f64::from(height)).max(1.0);
        let most = f64::from(width.max(height)) * (pixels as f64 / whole).sqrt();
        edge.min((most.floor() as u32).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(display: (u32, u32)) -> Source {
        Source {
            raw: None,
            bytes: Arc::new(Vec::new()),
            ext: "dng".into(),
            display,
        }
    }

    #[test]
    fn a_zoomed_crop_is_held_to_what_the_whole_develop_may_bind() {
        let photo = source((6000, 4000));
        assert_eq!(photo.held_edge(1500, 8 << 20), 1500);
        let held = photo.held_edge(6000, 8 << 20);
        let scale = f64::from(held) / 6000.0;
        assert!(6000.0 * 4000.0 * scale * scale <= f64::from(8 << 20));
        assert!(held > 3500);
    }

    #[test]
    fn the_developed_edge_fits_the_viewport_and_never_upscales() {
        let landscape = source((6000, 4000));
        let model = AdjustmentModel::default();
        assert_eq!(landscape.viewport_edge(&model, (1600, 1200)), 1600);
        assert_eq!(landscape.viewport_edge(&model, (3000, 1000)), 1500);
        assert_eq!(landscape.viewport_edge(&model, (20_000, 20_000)), 6000);
        let cropped = AdjustmentModel {
            crop: raw_core::types::Crop {
                left: 0.0,
                right: 0.5,
                ..raw_core::types::Crop::IDENTITY
            },
            ..AdjustmentModel::default()
        };
        assert_eq!(landscape.viewport_edge(&cropped, (1500, 2000)), 3000);
    }

    #[test]
    fn the_fast_phase_halves_the_edge_down_to_a_floor() {
        assert_eq!(Phase::Fast.edge(1600), 800);
        assert_eq!(Phase::Refine.edge(1600), 1600);
        assert_eq!(Phase::Fast.edge(300), 256);
    }
}
