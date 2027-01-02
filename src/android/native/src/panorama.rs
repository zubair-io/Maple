//! Merging RAW frames into a panorama with the classical matcher, as the desktop app's
//! `panorama.rs` does. The host hands over private copies of the frames in merge order and
//! gives the finished display PNG its name beside the first one.
use crate::native_detail::PatchView;
use maple_pano::{
    ba::RetentionPolicy,
    exif_embed::build_exif_blob,
    render::PngMetadata,
    stitch::{
        self, stitch_reusing, DisplayPng, FeatureEngine, PngCanvasSink, SolvedAlignment,
        StitchError, StitchOptions, StrategyRequest,
    },
};
use raw_core::{
    pano_memory::{PanoMemoryProfile, PanoStitchLoad},
    raw_dimensions,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, PoisonError,
    },
};

/// The solver recurses deeper than a Java thread's stack allows.
const STACK: usize = 64 * 1024 * 1024;
/// A merge that only fits below this many pixels is refused rather than saved this small.
const SMALLEST_CANVAS_PX: usize = 4_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choices {
    pub retention: RetentionPolicy,
    pub local_align: bool,
    pub strategy: StrategyRequest,
}

impl Choices {
    /// `strategy` is 0 for Auto, 1 for Rotation and 2 for Tile.
    pub fn new(drop_weak: bool, local_align: bool, strategy: u32) -> Result<Self, String> {
        Ok(Self {
            retention: if drop_weak {
                RetentionPolicy::Strict
            } else {
                RetentionPolicy::KeepAlignable
            },
            local_align,
            strategy: match strategy {
                0 => StrategyRequest::Auto,
                1 => StrategyRequest::Rotation,
                2 => StrategyRequest::Tile,
                _ => return Err("Unknown panorama strategy".to_owned()),
            },
        })
    }
}

/// A quick look at the panorama and about how large the merged one will be.
pub struct Previewed {
    pub size: (u32, u32),
    pub rgb: Vec<u8>,
    pub full: (u32, u32),
}

impl Previewed {
    pub fn leak(self) -> *mut PatchView {
        PatchView::leak(self.size.0, self.size.1, 0, self.rgb)
    }
}

/// One set of frames: what its preview solved, which the merge starts from, and how far
/// the running job has come.
pub struct Panorama {
    frames: Vec<PathBuf>,
    alignment: Mutex<Option<SolvedAlignment>>,
    /// The stage in the high half and its thousandths done in the low half.
    reached: AtomicU64,
}

impl Panorama {
    pub fn new(frames: Vec<PathBuf>) -> Self {
        Self {
            frames,
            alignment: Mutex::new(None),
            reached: AtomicU64::new(0),
        }
    }

    pub fn reached(&self) -> u64 {
        self.reached.load(Ordering::Acquire)
    }

    fn report(&self, stage: u32, fraction: f32) {
        let thousandths = (fraction.clamp(0.0, 1.0) * 1000.0) as u64;
        self.reached
            .store((u64::from(stage) << 32) | thousandths, Ordering::Release);
    }

    fn solved(&self) -> Option<SolvedAlignment> {
        self.alignment
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn keep(&self, alignment: SolvedAlignment) {
        *self
            .alignment
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(alignment);
    }

    /// Builds a preview from the frames' proxies; nothing is written beside them.
    pub fn preview(
        &self,
        choices: Choices,
        memory_limit: u64,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Previewed, String> {
        self.report(0, 0.0);
        let built = on_deep_stack(|| {
            let options = self.options(choices, memory_limit)?;
            stitch::preview(
                &self.frames,
                &options,
                self.solved().as_ref(),
                |stage, fraction| self.report(stage, fraction),
                cancelled,
            )
            .map_err(refusal)
        })?;
        self.keep(built.alignment);
        Ok(Previewed {
            size: (built.width, built.height),
            rgb: built
                .display_rgb16
                .iter()
                .map(|sample| (sample >> 8) as u8)
                .collect(),
            full: built.full_canvas_estimate,
        })
    }

    /// Stitches the frames into a display PNG at `destination`, which only holds a whole
    /// panorama when this succeeds.
    pub fn merge(
        &self,
        choices: Choices,
        memory_limit: u64,
        destination: &Path,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        self.report(0, 0.0);
        on_deep_stack(|| {
            let first = self.frames.first().ok_or("No frames to merge")?;
            let options = self.options(choices, memory_limit)?;
            let mut sink = PngCanvasSink::new(
                Some(DisplayPng {
                    path: destination.to_owned(),
                    meta: metadata(first),
                    sidecars: false,
                }),
                None,
            );
            stitch_reusing(
                &self.frames,
                &options,
                self.solved().as_ref(),
                &mut sink,
                |stage, fraction| self.report(stage, fraction),
                cancelled,
            )
            .map_err(refusal)?;
            sink.finish().map_err(|error| error.to_string())?;
            Ok(())
        })
    }

    fn options(&self, choices: Choices, memory_limit: u64) -> Result<StitchOptions, String> {
        let largest = self
            .frames
            .iter()
            .map(|frame| {
                raw_dimensions::from_file(frame)
                    .map(|[width, height]| u64::from(width) * u64::from(height))
                    .map_err(|error| error.to_string())
            })
            .try_fold(0, |largest, pixels| pixels.map(|it| largest.max(it)))?;
        let defaults = StitchOptions::default();
        let load = PanoStitchLoad {
            frame_count: self.frames.len() as u64,
            largest_frame_px: largest,
            proxy_long_edge: u64::from(defaults.proxy_long_edge),
            threads: rayon::current_num_threads() as u64,
            ml_matcher: false,
            profile: PanoMemoryProfile::Server,
        };
        Ok(StitchOptions {
            retention: choices.retention,
            local_align: choices.local_align,
            strategy: choices.strategy,
            feature_engine: FeatureEngine::Classical,
            max_canvas_px: canvas_within(&load, defaults.max_canvas_px, memory_limit)?,
            memory_limit_bytes: Some(memory_limit),
            ..defaults
        })
    }
}

/// The largest canvas, up to `most` pixels, whose blending stays within `limit` bytes.
fn canvas_within(load: &PanoStitchLoad, most: usize, limit: u64) -> Result<usize, String> {
    let per_pixel = load.profile.calibration().composite_bytes_per_canvas_pixel;
    let spare = limit.saturating_sub(load.composite_bytes(0, 0)) / per_pixel.max(1);
    let canvas = usize::try_from(spare).map_or(most, |pixels| pixels.min(most));
    if canvas < SMALLEST_CANVAS_PX {
        let smallest = load.composite_bytes(SMALLEST_CANVAS_PX as u64, 1);
        return Err(short_of_memory(smallest.max(load.head_bytes()), limit));
    }
    Ok(canvas)
}

fn short_of_memory(needed: u64, limit: u64) -> String {
    let gigabytes = |bytes: u64| bytes as f64 / 1e9;
    format!(
        "These photos need about {:.1} GB of memory and {:.1} GB is free. Close other apps, or merge fewer photos.",
        gigabytes(needed),
        gigabytes(limit)
    )
}

fn refusal(error: StitchError) -> String {
    match error {
        StitchError::Cancelled => "Cancelled".to_owned(),
        // The core's own wording names command-line flags, which the sheet does not have.
        StitchError::DegenerateGeometry(_) => {
            "These frames do not turn about one point. Try Auto or Tile.".to_owned()
        }
        StitchError::InsufficientMemory { needed, limit } => short_of_memory(needed, limit),
        StitchError::InsufficientScratchSpace {
            needed, available, ..
        } => format!(
            "These photos need about {:.1} GB of free storage while merging and {:.1} GB is free.",
            needed as f64 / 1e9,
            available as f64 / 1e9
        ),
        other => other.to_string(),
    }
}

/// The camera details of the first frame, carried into the panorama.
fn metadata(first: &Path) -> PngMetadata {
    let extension = first
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("dng")
        .to_lowercase();
    PngMetadata {
        exif_blob: std::fs::read(first)
            .ok()
            .and_then(|bytes| raw_core::read_exif(&bytes, &extension).ok())
            .and_then(|exif| build_exif_blob(&exif)),
        tag_srgb: true,
    }
}

fn on_deep_stack<T: Send>(work: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("panorama".into())
            .stack_size(STACK)
            .spawn_scoped(scope, work)
            .map_err(|error| error.to_string())?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

#[cfg(test)]
#[path = "panorama_tests.rs"]
mod tests;
