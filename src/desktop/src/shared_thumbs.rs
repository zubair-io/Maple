//! The portable thumbnail every Maple client shares, `<folder>/.maple/thumbs/<filename.ext>.avif`
//! (docs/caching.md § The on-share write contract). The packed tier in `hot_tier` sits in front.
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use image::RgbImage;

use crate::{library::Photo, relocate::Transfer};

pub const LONG_EDGE_PX: u32 = raw_core::avif::THUMBNAIL_LONG_EDGE_PX;
const AVIF_QUALITY: u8 = 55;
const MAX_ENTRY_BYTES: u64 = 8 * 1024 * 1024;

fn entry_path(original: &Path) -> Option<PathBuf> {
    let mut name = original.file_name()?.to_os_string();
    name.push(".avif");
    Some(original.parent()?.join(".maple").join("thumbs").join(name))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: SystemTime,
    len: u64,
}

impl Stamp {
    fn of(path: &Path) -> Option<Self> {
        let metadata = fs::metadata(path).ok()?;
        Some(Self {
            modified: metadata.modified().ok()?,
            len: metadata.len(),
        })
    }
}

/// The original's and the sidecar's state when a tile was started. An entry built from
/// inputs that have since changed is not published: its newer time would make it look fresh.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Inputs {
    original: Option<Stamp>,
    sidecar: Option<Stamp>,
}

impl Inputs {
    pub fn of(photo: &Photo) -> Self {
        Self {
            original: Stamp::of(&photo.path),
            sidecar: photo.sidecar_target().as_deref().and_then(Stamp::of),
        }
    }

    fn predate(&self, entry: SystemTime) -> bool {
        self.original.is_some_and(|stamp| stamp.modified <= entry)
            && self.sidecar.is_none_or(|stamp| stamp.modified <= entry)
    }
}

pub fn read_fresh(photo: &Photo, inputs: Inputs) -> Option<RgbImage> {
    let entry = entry_path(&photo.path)?;
    let metadata = fs::symlink_metadata(&entry).ok()?;
    let usable = metadata.is_file()
        && metadata.len() <= MAX_ENTRY_BYTES
        && inputs.predate(metadata.modified().ok()?);
    if !usable {
        return None;
    }
    let decoded = raw_core::raster::decode_raster(&fs::read(&entry).ok()?, Some("avif")).ok()?;
    RgbImage::from_raw(decoded.width, decoded.height, decoded.to_rgb_bytes())
}

/// Best effort: a folder that cannot be written only costs the next visit a render.
pub fn publish(photo: &Photo, built_from: Inputs, image: &RgbImage) {
    let _ = published(photo, built_from, image);
}

fn published(photo: &Photo, built_from: Inputs, image: &RgbImage) -> io::Result<()> {
    let entry = entry_path(&photo.path).ok_or(io::ErrorKind::InvalidInput)?;
    let thumbs = entry.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let bytes = raw_core::avif::encode_thumbnail(
        image.width(),
        image.height(),
        image.as_raw(),
        AVIF_QUALITY,
    )
    .map_err(io::Error::other)?;
    // Checked after the slow encode: an edit saved during it must not leave a stale entry
    // stamped newer than the sidecar.
    if Inputs::of(photo) != built_from {
        return Ok(());
    }
    plain_directory(thumbs.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    plain_directory(thumbs)?;
    raw_core::output_file::write_derived(&entry, &[&photo.path], &bytes)?;
    // An edit saved while the entry was being written would sit under an entry newer than it.
    if Inputs::of(photo) != built_from {
        let _ = fs::remove_file(&entry);
    }
    Ok(())
}

/// A symlinked cache folder would send the write wherever the folder's owner pointed it.
fn plain_directory(path: &Path) -> io::Result<()> {
    let checked = || match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(true),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the thumbnail folder is not a plain directory",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    };
    if checked()? {
        return Ok(());
    }
    match fs::create_dir(path) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
        _ => checked().map(drop),
    }
}

/// An entry is named for its photo and judged by times alone, and a move keeps the photo's
/// time, so the entry a name leaves behind would pass for the next photo given that name.
pub fn forget(original: &Path) {
    if let Some(entry) = entry_path(original) {
        let _ = fs::remove_file(entry);
    }
}

pub fn relocated(source: &Path, mode: Transfer, landed: &Path) {
    if mode == Transfer::Move {
        forget(source);
    }
    forget(landed);
}

#[cfg(test)]
#[path = "shared_thumbs/tests.rs"]
mod tests;
