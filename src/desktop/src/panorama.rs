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
    stitch::{
        stitch_reusing, DisplayPng, FeatureEngine, PngCanvasSink, StitchError, StitchOptions,
        StrategyRequest,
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

/// `<first frame>-pano.png` beside the first frame, numbered when that name is taken.
pub(crate) fn output(first: &Path) -> PathBuf {
    let folder = first.parent().unwrap_or(Path::new("."));
    let stem = first
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    std::iter::once(format!("{stem}-pano.png"))
        .chain((2..).map(|copy| format!("{stem}-pano-{copy}.png")))
        .map(|name| folder.join(name))
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| folder.join(format!("{stem}-pano.png")))
}

fn refusal(error: StitchError) -> String {
    match error {
        StitchError::Cancelled => "Cancelled".to_owned(),
        StitchError::DegenerateGeometry(detail) => {
            format!("These frames do not turn about one point ({detail}). Try Auto or Tile.")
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

/// Stitches `frames` and names the file written. Nothing is left behind on a failure or
/// a cancel: the PNG takes its name only once it is whole.
pub(crate) fn stitch(
    frames: &[PathBuf],
    choices: Choices,
    progress: impl FnMut(u32, f32),
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    let first = frames.first().ok_or("No frames to merge")?;
    let written = output(first);
    let options = StitchOptions {
        retention: choices.retention,
        local_align: choices.local_align,
        strategy: choices.strategy,
        feature_engine: FeatureEngine::Classical,
        ..StitchOptions::default()
    };
    let mut sink = PngCanvasSink::new(
        Some(DisplayPng {
            path: written.clone(),
            meta: metadata(first),
            sidecars: false,
        }),
        None,
    );
    stitch_reusing(frames, &options, None, &mut sink, progress, || {
        cancel.load(Ordering::Acquire)
    })
    .map_err(refusal)?;
    sink.finish().map_err(|error| error.to_string())?;
    Ok(written)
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
    fn the_panorama_takes_a_name_nothing_holds() {
        let folder = tempfile::tempdir().unwrap();
        let first = folder.path().join("IMG_0001.dng");
        assert_eq!(output(&first), folder.path().join("IMG_0001-pano.png"));
        std::fs::write(folder.path().join("IMG_0001-pano.png"), b"").unwrap();
        std::fs::write(folder.path().join("IMG_0001-pano-2.png"), b"").unwrap();
        assert_eq!(output(&first), folder.path().join("IMG_0001-pano-3.png"));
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
            |_, _| {},
            &cancel
        )
        .is_err());
        assert!(!folder.path().join("one-pano.png").exists());
    }
}
