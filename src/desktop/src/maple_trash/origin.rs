//! Where a trashed photo came from, kept beside it as `<name>.origpath` the way the
//! Windows app does: the trash numbers a second `IMG_1.dng`, so its place in the trash
//! no longer says what it was called.
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use raw_core::filename::TRASH_ORIGINAL_PATH_SUFFIX;

pub(super) fn is_record(name: &str) -> bool {
    name.to_lowercase().ends_with(TRASH_ORIGINAL_PATH_SUFFIX)
}

fn record_of(trashed: &Path) -> PathBuf {
    let mut name = trashed.file_name().unwrap_or_default().to_os_string();
    name.push(TRASH_ORIGINAL_PATH_SUFFIX);
    trashed.with_file_name(name)
}

/// Best effort: without the record a restore falls back to the photo's place in the trash.
pub(super) fn record(trashed: &Path, original: &Path) {
    let native: PathBuf = original.components().collect();
    let _ = fs::write(record_of(trashed), native.to_string_lossy().as_bytes());
}

/// The recorded path under the saved folder. The record is a file on a drive anyone may
/// write to, so one that is absolute, climbs out, or names Maple's own folder is ignored.
pub(super) fn recorded(trashed: &Path) -> Option<PathBuf> {
    let written = fs::read_to_string(record_of(trashed)).ok()?;
    let segments: Vec<&str> = written.trim().split(['/', '\\']).collect();
    let drive = segments
        .first()
        .is_some_and(|first| first.len() == 2 && first.ends_with(':'));
    if drive || segments.iter().any(|segment| segment.is_empty()) {
        return None;
    }
    let path: PathBuf = segments.into_iter().collect();
    let plain = path.components().all(|part| match part {
        Component::Normal(name) => !name.eq_ignore_ascii_case(".maple"),
        _ => false,
    });
    (plain && path.file_name().is_some()).then_some(path)
}

pub(super) fn forget(trashed: &Path) {
    let _ = fs::remove_file(record_of(trashed));
}
