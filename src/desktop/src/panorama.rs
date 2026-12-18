//! Merging RAW frames into a panorama with the classical matcher, as `maple_pano_stitch`
//! does for the Mac: the frames stitch in file-name order and the display PNG lands
//! beside the first one, under a name nothing there holds.
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use maple_pano::{
    ba::RetentionPolicy,
    exif_embed::build_exif_blob,
    render::PngMetadata,
    seam::{SeamConstraintsRequest, SeamStrategy},
    stitch::{
        stitch_reusing, DisplayPng, FeatureEngine, PngCanvasSink, SolvedAlignment, StitchError,
        StitchOptions, StrategyRequest,
    },
};

use crate::library::{MediaKind, Photo};

pub(crate) const MINIMUM_FRAMES: usize = 2;

/// What `stitch` reports as it goes, by the stage numbers `maple_pano::stitch` counts.
pub(crate) const STAGES: [&str; 6] = [
    "Reading frames",
    "Finding features",
    "Matching frames",
    "Refining matches",
    "Solving alignment",
    "Blending",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Choices {
    pub(crate) retention: RetentionPolicy,
    pub(crate) local_align: bool,
    pub(crate) strategy: StrategyRequest,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            retention: RetentionPolicy::KeepAlignable,
            local_align: true,
            strategy: StrategyRequest::Auto,
        }
    }
}

/// The RAW photos among `photos`, in file-name order whatever their case.
pub(crate) fn frames<'a>(photos: impl IntoIterator<Item = &'a Photo>) -> Vec<PathBuf> {
    let mut frames: Vec<&Photo> = photos
        .into_iter()
        .filter(|photo| photo.kind == MediaKind::Raw)
        .collect();
    frames.sort_by_cached_key(|photo| photo.name.to_lowercase());
    frames.into_iter().map(|photo| photo.path.clone()).collect()
}

const NAMES_TRIED: usize = 1000;

/// `<first frame>-pano.png` beside the first frame, then numbered names.
fn names(first: &Path) -> impl Iterator<Item = PathBuf> {
    let folder = first.parent().unwrap_or(Path::new(".")).to_owned();
    let stem = first
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    std::iter::once(format!("{stem}-pano.png"))
        .chain((2..).map(move |copy| format!("{stem}-pano-{copy}.png")))
        .map(move |name| folder.join(name))
        .take(NAMES_TRIED)
}

/// Whether `staged` now also stands at `name`; false when the name was already taken.
fn claimed(staged: &Path, name: &Path) -> std::io::Result<bool> {
    let taken = |error: &std::io::Error| error.kind() == std::io::ErrorKind::AlreadyExists;
    match std::fs::hard_link(staged, name) {
        Ok(()) => return Ok(true),
        Err(error) if taken(&error) => return Ok(false),
        // A volume without hard links: copy into a file only this call can have made.
        Err(_) => {}
    }
    let mut copy = match std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(name)
    {
        Ok(copy) => copy,
        Err(error) if taken(&error) => return Ok(false),
        Err(error) => return Err(error),
    };
    let copied = std::fs::File::open(staged)
        .and_then(|mut whole| std::io::copy(&mut whole, &mut copy))
        .and_then(|_| copy.sync_all());
    if let Err(error) = copied {
        let _ = std::fs::remove_file(name);
        return Err(error);
    }
    Ok(true)
}

/// Gives the finished file the first name nothing holds, create-only, so a file that
/// took a name while the frames were stitching is never replaced.
fn published(staged: &Path, first: &Path) -> Result<PathBuf, String> {
    let placed = names(first)
        .find_map(|name| match claimed(staged, &name) {
            Ok(true) => Some(Ok(name)),
            Ok(false) => None,
            Err(error) => Some(Err(error.to_string())),
        })
        .unwrap_or_else(|| Err("Every panorama name in this folder is taken".to_owned()));
    let _ = std::fs::remove_file(staged);
    placed
}

fn refusal(error: StitchError) -> String {
    match error {
        StitchError::Cancelled => "Cancelled".to_owned(),
        // The core's own wording names command-line flags, which the sheet does not have.
        StitchError::DegenerateGeometry(_) => {
            "These frames do not turn about one point. Try Auto or Tile.".to_owned()
        }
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
    let exif_blob = std::fs::read(first)
        .ok()
        .and_then(|bytes| raw_core::read_exif(&bytes, &extension).ok())
        .and_then(|exif| build_exif_blob(&exif));
    PngMetadata {
        exif_blob,
        tag_srgb: true,
    }
}

/// Seam regions need the graph-cut seam, which the default seam cannot honour them with.
fn options(choices: Choices, seams: Option<SeamConstraintsRequest>) -> StitchOptions {
    let seam_strategy = if seams.is_some() {
        SeamStrategy::GraphCut
    } else {
        SeamStrategy::default()
    };
    StitchOptions {
        seam_strategy,
        seam_constraints: seams,
        retention: choices.retention,
        local_align: choices.local_align,
        strategy: choices.strategy,
        feature_engine: FeatureEngine::Classical,
        ..StitchOptions::default()
    }
}

/// A quick look at the panorama these choices give, about 2048 pixels on its long edge.
pub(crate) struct Previewed {
    pub(crate) size: (u32, u32),
    /// BGRA rows, opaque.
    pub(crate) bgra: Vec<u8>,
    /// About how large the merged panorama will be.
    pub(crate) full: (u32, u32),
    /// Whether the frames were laid out as a mosaic, which takes no seam regions.
    pub(crate) tile: bool,
    /// How the frames fit together, which the merge starts from instead of matching again.
    pub(crate) alignment: SolvedAlignment,
}

/// Builds the preview from the frames' proxies, starting from `offered` when it still
/// fits the frames and the strategy. Nothing is written.
pub(crate) fn preview(
    frames: &[PathBuf],
    choices: Choices,
    seams: Option<SeamConstraintsRequest>,
    offered: Option<&SolvedAlignment>,
    progress: impl FnMut(u32, f32),
    cancel: &AtomicBool,
) -> Result<Previewed, String> {
    let options = options(choices, seams);
    let built = maple_pano::stitch::preview(frames, &options, offered, progress, || {
        cancel.load(Ordering::Acquire)
    })
    .map_err(refusal)?;
    let byte = |sample: u16| (sample >> 8) as u8;
    let bgra = built
        .display_rgb16
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|&[red, green, blue]| [byte(blue), byte(green), byte(red), u8::MAX])
        .collect();
    Ok(Previewed {
        size: (built.width, built.height),
        bgra,
        full: built.full_canvas_estimate,
        tile: built.strategy == maple_pano::strategy::Strategy::Tile,
        alignment: built.alignment,
    })
}

/// Stitches `frames` and names the file written, starting from `offered` when a preview
/// already solved how they fit. Nothing is left behind on a failure or a cancel: the PNG
/// takes its name only once it is whole.
pub(crate) fn stitch(
    frames: &[PathBuf],
    choices: Choices,
    seams: Option<SeamConstraintsRequest>,
    offered: Option<&SolvedAlignment>,
    progress: impl FnMut(u32, f32),
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    let first = frames.first().ok_or("No frames to merge")?;
    let folder = first.parent().unwrap_or(Path::new("."));
    let staged = folder.join(format!(".{}.pano", uuid::Uuid::new_v4()));
    let options = options(choices, seams);
    let mut sink = PngCanvasSink::new(
        Some(DisplayPng {
            path: staged.clone(),
            meta: metadata(first),
            sidecars: false,
        }),
        None,
    );
    stitch_reusing(frames, &options, offered, &mut sink, progress, || {
        cancel.load(Ordering::Acquire)
    })
    .map_err(refusal)?;
    sink.finish().map_err(|error| error.to_string())?;
    published(&staged, first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(folder: &Path, name: &str) -> Photo {
        std::fs::write(folder.join(name), b"frame").unwrap();
        crate::library::files(folder)
            .unwrap()
            .into_iter()
            .find(|photo| photo.name == name)
            .unwrap()
    }

    #[test]
    fn only_raw_frames_merge_and_in_name_order() {
        let folder = tempfile::tempdir().unwrap();
        let photos = ["b.DNG", "A.dng", "c.jpg", "a2.cr2"].map(|name| photo(folder.path(), name));
        let names: Vec<_> = frames(&photos)
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["A.dng", "a2.cr2", "b.DNG"]);
    }

    #[test]
    fn the_panorama_takes_a_name_nothing_holds_and_replaces_none() {
        let folder = tempfile::tempdir().unwrap();
        let first = folder.path().join("IMG_0001.dng");
        let stage = |bytes: &[u8]| {
            let staged = folder.path().join(".staged.pano");
            std::fs::write(&staged, bytes).unwrap();
            staged
        };
        let plain = folder.path().join("IMG_0001-pano.png");
        assert_eq!(published(&stage(b"one"), &first).unwrap(), plain);
        std::fs::write(folder.path().join("IMG_0001-pano-2.png"), b"theirs").unwrap();
        let third = folder.path().join("IMG_0001-pano-3.png");
        assert_eq!(published(&stage(b"two"), &first).unwrap(), third);
        assert_eq!(std::fs::read(&plain).unwrap(), b"one");
        assert_eq!(
            std::fs::read(folder.path().join("IMG_0001-pano-2.png")).unwrap(),
            b"theirs"
        );
        assert_eq!(std::fs::read(&third).unwrap(), b"two");
        assert!(!folder.path().join(".staged.pano").exists());
    }

    #[test]
    fn too_few_frames_are_refused_and_nothing_is_written() {
        let folder = tempfile::tempdir().unwrap();
        let only = folder.path().join("one.dng");
        std::fs::write(&only, b"frame").unwrap();
        let cancel = AtomicBool::new(false);
        assert!(stitch(
            std::slice::from_ref(&only),
            Choices::default(),
            None,
            None,
            |_, _| {},
            &cancel
        )
        .is_err());
        assert!(!folder.path().join("one-pano.png").exists());
    }
}
