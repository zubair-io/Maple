//! One-level folder listing: the photos the grid shows, sorted by name.
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const RASTER_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "tif", "tiff"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaKind {
    Raw,
    Raster,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Photo {
    pub path: PathBuf,
    pub name: String,
    pub kind: MediaKind,
    pub modified_ns: u128,
    pub size: u64,
}

pub fn media_kind(path: &Path) -> Option<MediaKind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if RASTER_EXTENSIONS.contains(&extension.as_str()) {
        return Some(MediaKind::Raster);
    }
    raw_core::view::auto_profile::preview_coverage::is_supported_raw(path).then_some(MediaKind::Raw)
}

fn photo(path: PathBuf) -> Option<Photo> {
    let kind = media_kind(&path)?;
    let metadata = fs::metadata(&path)
        .ok()
        .filter(|metadata| metadata.is_file())?;
    let modified_ns = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some(Photo {
        path,
        name,
        kind,
        modified_ns,
        size: metadata.len(),
    })
}

/// Hidden entries (the `.maple/` cache among them) and unreadable entries are skipped.
pub fn scan(folder: &Path) -> std::io::Result<Vec<Photo>> {
    let folder = fs::canonicalize(folder)?;
    let mut photos: Vec<Photo> = fs::read_dir(&folder)?
        .filter_map(Result::ok)
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|entry| photo(entry.path()))
        .collect();
    photos.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(photos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_photos_by_name_and_skips_hidden_and_other_files() {
        let folder =
            std::env::temp_dir().join(format!("maple-desktop-scan-{}", std::process::id()));
        fs::create_dir_all(folder.join(".maple")).unwrap();
        for name in ["b.JPG", "a.dng", "notes.txt", ".hidden.jpg"] {
            fs::write(folder.join(name), b"x").unwrap();
        }
        let names: Vec<(String, MediaKind)> = scan(&folder)
            .unwrap()
            .into_iter()
            .map(|photo| (photo.name, photo.kind))
            .collect();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(
            names,
            vec![
                ("a.dng".to_owned(), MediaKind::Raw),
                ("b.JPG".to_owned(), MediaKind::Raster),
            ]
        );
    }

    #[test]
    fn photo_paths_are_canonical_whatever_folder_spelling() {
        let folder =
            std::env::temp_dir().join(format!("maple-desktop-canonical-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.jpg"), b"x").unwrap();
        let roundabout = folder.join("..").join(folder.file_name().unwrap());
        let photos = scan(&roundabout).unwrap();
        let canonical = fs::canonicalize(folder.join("a.jpg")).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(photos[0].path, canonical);
    }
}
