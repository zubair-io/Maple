//! One-level folder listing: the photos the grid shows, sorted by name, and which have sidecars.
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub(crate) const RASTER_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "tif", "tiff"];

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
    /// The sidecar as the listing spelled it, which may differ in case from the name Maple writes.
    pub sidecar: Option<PathBuf>,
}

impl Photo {
    /// The sidecar a change to this photo goes to: the listed one, else the one Maple names.
    /// A RAW and a JPEG with the same stem share it.
    pub fn sidecar_target(&self) -> Option<PathBuf> {
        self.sidecar
            .clone()
            .or_else(|| maple_sidecar::sidecar_path(&self.path).ok())
    }
}

/// The file's extension in capitals, as the list and Inspect name its format.
pub(crate) fn format_of(photo: &Photo) -> String {
    photo
        .path
        .extension()
        .map(|extension| extension.to_string_lossy().to_uppercase())
        .unwrap_or_default()
}

pub fn media_kind(path: &Path) -> Option<MediaKind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if RASTER_EXTENSIONS.contains(&extension.as_str()) {
        return Some(MediaKind::Raster);
    }
    raw_core::view::auto_profile::preview_coverage::is_supported_raw(path).then_some(MediaKind::Raw)
}

fn photo(path: PathBuf, sidecars: &Sidecars) -> Option<Photo> {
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
    let sidecar = sidecars.paired_with(&path);
    Some(Photo {
        path,
        name,
        kind,
        modified_ns,
        size: metadata.len(),
        sidecar,
    })
}

/// The folder's sidecars, matched to photos by the exact name Maple writes and, failing
/// that, case-insensitively when exactly one sidecar fits and no other photo owns it by
/// its exact name (so `a.jpg` and `A.jpg` never share `a.xmp`).
struct Sidecars {
    exact: HashSet<String>,
    folded: HashMap<String, Vec<PathBuf>>,
    claimed: HashSet<String>,
}

impl Sidecars {
    fn list(entries: &[PathBuf]) -> Self {
        let names = |path: &PathBuf| Some(path.file_name()?.to_string_lossy().into_owned());
        let sidecars: Vec<(String, &PathBuf)> = entries
            .iter()
            .filter_map(|path| Some((names(path)?, path)))
            .filter(|(name, _)| name.to_lowercase().ends_with(".xmp"))
            .collect();
        let folded = sidecars.iter().fold(
            HashMap::new(),
            |mut folded: HashMap<_, Vec<_>>, (name, path)| {
                folded
                    .entry(name.to_lowercase())
                    .or_default()
                    .push((*path).clone());
                folded
            },
        );
        let claimed = entries
            .iter()
            .filter(|path| media_kind(path).is_some())
            .filter_map(|path| names(&maple_sidecar::sidecar_path(path).ok()?))
            .collect();
        Self {
            exact: sidecars.into_iter().map(|(name, _)| name).collect(),
            folded,
            claimed,
        }
    }

    fn paired_with(&self, photo: &Path) -> Option<PathBuf> {
        let expected = maple_sidecar::sidecar_path(photo).ok()?;
        let name = expected.file_name()?.to_string_lossy().into_owned();
        if self.exact.contains(&name) {
            return Some(expected);
        }
        match self.folded.get(&name.to_lowercase())?.as_slice() {
            [only] => {
                let only_name = only.file_name()?.to_string_lossy().into_owned();
                (!self.claimed.contains(&only_name)).then(|| only.clone())
            }
            _ => None,
        }
    }
}

/// Hidden entries (the `.maple/` cache among them) and unreadable entries are skipped.
/// Sidecars are matched from the same listing, so no photo costs an extra file probe.
pub fn scan(folder: &Path) -> std::io::Result<Vec<Photo>> {
    listing(folder, true)
}

/// The grid's tiles: a RAW and its JPEG as one unless the user asked for both.
pub fn listing(folder: &Path, pairs_as_one: bool) -> std::io::Result<Vec<Photo>> {
    let photos = files(folder)?;
    Ok(if pairs_as_one {
        fold_raw_jpeg_pairs(photos)
    } else {
        photos
    })
}

/// Every photo file in the folder, a RAW's JPEG too, which `scan` shows as one tile.
pub fn files(folder: &Path) -> std::io::Result<Vec<Photo>> {
    let folder = fs::canonicalize(folder)?;
    let entries: Vec<PathBuf> = fs::read_dir(&folder)?
        .filter_map(Result::ok)
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .collect();
    let sidecars = Sidecars::list(&entries);
    let mut photos: Vec<Photo> = entries
        .into_iter()
        .filter_map(|path| photo(path, &sidecars))
        .collect();
    photos.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(photos)
}

/// A RAW and the JPEG beside it with the same name show as the RAW's one tile, as on the
/// Mac (RawJpegPairing): only when that name has exactly one RAW and one `.jpg`/`.jpeg`,
/// since the two share one sidecar and two tiles would edit the same file.
fn fold_raw_jpeg_pairs(photos: Vec<Photo>) -> Vec<Photo> {
    let stem = |photo: &Photo| {
        photo
            .path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_lowercase())
    };
    let is_jpeg = |photo: &Photo| {
        photo.path.extension().is_some_and(|extension| {
            matches!(
                extension.to_string_lossy().to_lowercase().as_str(),
                "jpg" | "jpeg"
            )
        })
    };
    let mut by_stem: HashMap<String, (usize, usize)> = HashMap::new();
    for photo in &photos {
        if let Some(stem) = stem(photo) {
            let (raws, jpegs) = by_stem.entry(stem).or_default();
            match (photo.kind, is_jpeg(photo)) {
                (MediaKind::Raw, _) => *raws += 1,
                (_, true) => *jpegs += 1,
                _ => {}
            }
        }
    }
    photos
        .into_iter()
        .filter(|photo| {
            !is_jpeg(photo) || stem(photo).and_then(|stem| by_stem.get(&stem)) != Some(&(1, 1))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_photos_by_name_and_skips_hidden_and_other_files() {
        let folder =
            std::env::temp_dir().join(format!("maple-desktop-scan-{}", std::process::id()));
        fs::create_dir_all(folder.join(".maple")).unwrap();
        for name in ["b.JPG", "a.dng", "a.XMP", "notes.txt", ".hidden.jpg"] {
            fs::write(folder.join(name), b"x").unwrap();
        }
        let names: Vec<(String, MediaKind, bool)> = scan(&folder)
            .unwrap()
            .into_iter()
            .map(|photo| (photo.name, photo.kind, photo.sidecar.is_some()))
            .collect();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(
            names,
            vec![
                ("a.dng".to_owned(), MediaKind::Raw, true),
                ("b.JPG".to_owned(), MediaKind::Raster, false),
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

    #[test]
    fn photos_differing_only_in_case_keep_their_own_sidecars() {
        let folder =
            std::env::temp_dir().join(format!("maple-desktop-scan-case-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for name in [
            "a.jpg", "A.jpg", "a.xmp", "A.xmp", "b.jpg", "B.XMP", "c.jpg", "C.jpg", "c.xmp",
        ] {
            fs::write(folder.join(name), b"x").unwrap();
        }
        // A case-insensitive disk keeps one file per folded name; skip there.
        let distinct = fs::read_dir(&folder).unwrap().count();
        let pairs: Vec<(String, Option<String>)> = scan(&folder)
            .unwrap()
            .into_iter()
            .map(|photo| {
                let sidecar = photo
                    .sidecar
                    .map(|path| path.file_name().unwrap().to_string_lossy().into_owned());
                (photo.name, sidecar)
            })
            .collect();
        fs::remove_dir_all(&folder).unwrap();
        if distinct < 9 {
            return;
        }
        let paired = |name: &str| {
            pairs
                .iter()
                .find(|(photo, _)| photo == name)
                .unwrap()
                .1
                .clone()
        };
        assert_eq!(paired("a.jpg").as_deref(), Some("a.xmp"));
        assert_eq!(paired("A.jpg").as_deref(), Some("A.xmp"));
        assert_eq!(paired("b.jpg").as_deref(), Some("B.XMP"));
        assert_eq!(paired("c.jpg").as_deref(), Some("c.xmp"));
        assert_eq!(paired("C.jpg"), None);
    }

    #[test]
    fn a_raw_and_its_jpeg_fold_into_the_raws_one_tile() {
        let folder =
            std::env::temp_dir().join(format!("maple-desktop-scan-pair-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for name in ["a.dng", "A.JPG", "b.jpg", "c.dng", "c.jpg", "c.jpeg"] {
            fs::write(folder.join(name), b"x").unwrap();
        }
        let distinct = fs::read_dir(&folder).unwrap().count();
        let names: Vec<String> = scan(&folder)
            .unwrap()
            .into_iter()
            .map(|photo| photo.name)
            .collect();
        let every = files(&folder).unwrap().len();
        let shared = maple_sidecar::sidecar_path(&folder.join("a.dng")).unwrap()
            == maple_sidecar::sidecar_path(&folder.join("a.jpg")).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert!(shared);
        assert_eq!(every, distinct);
        if distinct == 6 {
            assert_eq!(names, ["a.dng", "b.jpg", "c.dng", "c.jpeg", "c.jpg"]);
        }
    }
}
