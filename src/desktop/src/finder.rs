//! Copy and Reveal in Finder for the grid's context menu, done as the Mac app does them.
//! Copy stages copies in a temporary folder first (`AssetFileClipboard`), so a paste
//! that moves the files moves the copies, never the originals.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Mutex,
};

use crate::library::{media_kind, MediaKind};

/// A folder's files by lowercased stem: how many RAWs carry it, and its `.jpg`/`.jpeg` files.
type Stems = HashMap<String, (usize, Vec<PathBuf>)>;

fn stems(folder: &Path) -> Stems {
    let is_jpeg = |path: &Path| {
        path.extension().is_some_and(|extension| {
            matches!(
                extension.to_string_lossy().to_lowercase().as_str(),
                "jpg" | "jpeg"
            )
        })
    };
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_dir()))
        .map(|entry| entry.path())
        .fold(Stems::new(), |mut stems, path| {
            if let Some(stem) = path.file_stem() {
                let (raws, jpegs) = stems
                    .entry(stem.to_string_lossy().to_lowercase())
                    .or_default();
                if media_kind(&path) == Some(MediaKind::Raw) {
                    *raws += 1;
                } else if is_jpeg(&path) {
                    jpegs.push(path);
                }
            }
            stems
        })
}

/// The JPEG folded under a RAW's tile travels with it, as the Mac's stack companion does:
/// the one `.jpg`/`.jpeg` beside the one RAW of that name, in any case, which is when the
/// grid folds the pair. Each file is listed once, and each folder is read once.
pub fn with_companions(photos: &[(PathBuf, bool)]) -> Vec<PathBuf> {
    let mut folders: HashMap<PathBuf, Stems> = HashMap::new();
    let mut companion = |raw: &Path| -> Option<PathBuf> {
        let stem = raw.file_stem()?.to_string_lossy().to_lowercase();
        let folder = raw.parent()?;
        let (raws, jpegs) = folders
            .entry(folder.to_path_buf())
            .or_insert_with(|| stems(folder))
            .get(&stem)?;
        match (raws, jpegs.as_slice()) {
            (1, [jpeg]) => Some(jpeg.clone()),
            _ => None,
        }
    };
    let mut seen = HashSet::new();
    photos
        .iter()
        .flat_map(|(photo, is_raw)| {
            let jpeg = if *is_raw { companion(photo) } else { None };
            std::iter::once(photo.clone()).chain(jpeg)
        })
        .filter(|path| seen.insert(path.clone()))
        .collect()
}

fn staging_root() -> PathBuf {
    std::env::temp_dir().join("Maple Clipboard")
}

/// One Copy stages, publishes or clears at a time, so none removes another's files.
static STAGING: Mutex<()> = Mutex::new(());

/// Removes every staged batch at launch, as the Mac does.
pub fn clear_staged() {
    let _held = STAGING.lock();
    let _ = std::fs::remove_dir_all(staging_root());
}

fn batch_stamp(batch: &Path) -> Option<u128> {
    batch.file_name()?.to_str()?.parse().ok()
}

fn staged_before(batch: &Path, newest: u128) -> bool {
    batch_stamp(batch).is_some_and(|stamp| stamp < newest)
}

/// Once `published` is on the pasteboard, removes the batches staged before it. A batch
/// staged after it belongs to a newer Copy that is still on its way to the pasteboard.
pub fn clear_staged_before(published: &Path) {
    let _held = STAGING.lock();
    let Some(newest) = batch_stamp(published) else {
        return;
    };
    let Ok(batches) = std::fs::read_dir(staging_root()) else {
        return;
    };
    batches
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|batch| staged_before(batch, newest))
        .for_each(|batch| {
            let _ = std::fs::remove_dir_all(batch);
        });
}

/// Copies `files` into a fresh batch, each in its own folder so equal names can't
/// collide: the batch and the staged paths, or why it failed (nothing left behind).
pub fn stage(files: &[PathBuf]) -> Result<(PathBuf, Vec<PathBuf>), String> {
    let _held = STAGING.lock();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let batch = staging_root().join(stamp.to_string());
    let staged: Result<Vec<PathBuf>, String> = files
        .iter()
        .enumerate()
        .map(|(position, file)| {
            let name = file.file_name().ok_or("a photo without a name")?;
            let folder = batch.join(position.to_string());
            std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            let staged = folder.join(name);
            std::fs::copy(file, &staged).map_err(|error| format!("{}: {error}", file.display()))?;
            Ok(staged)
        })
        .collect();
    match staged {
        Ok(staged) => Ok((batch, staged)),
        Err(error) => {
            let _ = std::fs::remove_dir_all(&batch);
            Err(error)
        }
    }
}

#[cfg(target_os = "macos")]
fn file_urls(paths: &[PathBuf]) -> Vec<objc2::rc::Retained<objc2_foundation::NSURL>> {
    paths
        .iter()
        .filter_map(|path| path.to_str())
        .map(|path| {
            objc2_foundation::NSURL::fileURLWithPath(&objc2_foundation::NSString::from_str(path))
        })
        .collect()
}

/// Puts the files on the general pasteboard, as Finder's own Copy does.
#[cfg(target_os = "macos")]
pub fn publish(paths: &[PathBuf]) -> bool {
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSPasteboard, NSPasteboardWriting};
    let objects: Vec<_> = file_urls(paths)
        .into_iter()
        .map(ProtocolObject::<dyn NSPasteboardWriting>::from_retained)
        .collect();
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    pasteboard.writeObjects(&objc2_foundation::NSArray::from_retained_slice(&objects))
}

/// Opens Finder with every one of `paths` selected.
#[cfg(target_os = "macos")]
pub fn reveal(paths: &[PathBuf], _cx: &gpui::App) {
    let urls = file_urls(paths);
    objc2_app_kit::NSWorkspace::sharedWorkspace()
        .activateFileViewerSelectingURLs(&objc2_foundation::NSArray::from_retained_slice(&urls));
}

#[cfg(not(target_os = "macos"))]
pub fn reveal(paths: &[PathBuf], cx: &gpui::App) {
    if let Some(first) = paths.first() {
        // A Store install keeps its files elsewhere than the path it wrote them to, which
        // only the canonical path tells; Explorer needs that path in its ordinary form.
        let real = std::fs::canonicalize(first).unwrap_or_else(|_| first.clone());
        cx.reveal_path(&crate::folders::plain(&real));
    }
}

/// What the menu item says, after the platform's file manager.
pub const REVEAL_LABEL: &str = if cfg!(target_os = "macos") {
    "Reveal in Finder"
} else if cfg!(target_os = "windows") {
    "Show in Explorer"
} else {
    "Show in Folder"
};

#[cfg(test)]
mod tests {
    use super::{stage, staged_before, with_companions};
    use std::path::Path;

    #[test]
    fn a_raw_brings_its_jpeg_once_and_staging_keeps_equal_names_apart() {
        let folder = std::env::temp_dir().join(format!("maple-finder-{}", std::process::id()));
        let other = folder.join("other");
        std::fs::create_dir_all(&other).unwrap();
        let raw = folder.join("A.dng");
        std::fs::write(&raw, b"raw").unwrap();
        std::fs::write(folder.join("a.jpg"), b"jpeg").unwrap();
        let twin = other.join("A.dng");
        std::fs::write(&twin, b"twin").unwrap();
        let files = with_companions(&[(raw.clone(), true), (raw.clone(), true), (twin, true)]);
        assert_eq!(files.len(), 3);
        let (batch, staged) = stage(&files).unwrap();
        assert_eq!(staged.len(), 3);
        assert!(staged
            .iter()
            .all(|path| path.is_file() && path.starts_with(&batch)));
        assert_eq!(std::fs::read(&staged[2]).unwrap(), b"twin");
        assert_eq!(std::fs::read(&raw).unwrap(), b"raw");
        std::fs::remove_dir_all(&batch).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn an_ambiguous_name_brings_no_jpeg_as_the_grid_shows_it_unfolded() {
        let folder =
            std::env::temp_dir().join(format!("maple-finder-twins-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let raw = folder.join("a.dng");
        ["a.dng", "a.jpg", "a.jpeg"]
            .iter()
            .for_each(|name| std::fs::write(folder.join(name), b"x").unwrap());
        assert_eq!(with_companions(&[(raw.clone(), true)]), vec![raw]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_batches_older_than_the_published_one_are_stale() {
        assert!(staged_before(Path::new("/tmp/Maple Clipboard/10"), 20));
        assert!(!staged_before(Path::new("/tmp/Maple Clipboard/20"), 20));
        assert!(!staged_before(Path::new("/tmp/Maple Clipboard/30"), 20));
        assert!(!staged_before(Path::new("/tmp/Maple Clipboard/notes"), 20));
    }
}
