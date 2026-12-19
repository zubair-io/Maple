//! Move to Trash for the grid, as the Mac app does it for a local folder
//! (`LocalFileOperations+Trash`): the photo goes to the system's own trash, with the edit
//! files only it reads (its sidecar, workflow variants and conflict copies). While another
//! photo of the same name still reads them they stay, and the trash gets copies.
//! Nothing here deletes: a file the system trash refuses goes to Maple's own trash on its
//! saved folder (`maple_trash`), and stays where it is when that refuses it too.
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::{Path, PathBuf},
    sync::LazyLock,
};

use raw_core::{filename::PAIRED_SIDECAR_SUFFIX_PATTERN, workflow::WORKFLOW_UUID_PATTERN};
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use crate::library::media_kind;

pub const LABEL: &str = if cfg!(target_os = "windows") {
    "Move to Recycle Bin"
} else {
    "Move to Trash"
};

static STAGING_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.tmp\.[0-9]+[-.][0-9A-Fa-f]+$").expect("a fixed pattern"));
static VARIANT_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^\.v(?:{WORKFLOW_UUID_PATTERN})\.xmp$")).expect("a fixed pattern")
});
static CONFLICT_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!("^(?i:{PAIRED_SIDECAR_SUFFIX_PATTERN})$")).expect("a fixed pattern")
});

/// Two names are one file's when their keys match: NFC and lowercased, on every volume,
/// because the grid pairs a sidecar to its photo whatever the case (`library::Sidecars`).
/// That reads more photos as still using an edit file, so more stay in place, never fewer.
pub(crate) fn key(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

pub(crate) fn sidecar_name(photo_name: &str) -> Option<String> {
    let sidecar = maple_sidecar::sidecar_path(Path::new(photo_name)).ok()?;
    Some(sidecar.file_name()?.to_string_lossy().into_owned())
}

/// The name a photo's sidecar carries before `.xmp`: the whole name for a video.
pub(crate) fn sidecar_stem(photo_name: &str) -> Option<String> {
    Some(sidecar_name(photo_name)?.strip_suffix(".xmp")?.to_owned())
}

/// A copy in flight under a staging name, which no listing shows.
pub(crate) fn is_staging(name: &str) -> bool {
    STAGING_NAME.is_match(name)
}

/// A file that can own edits: a photo the grid lists, or a video, whose sidecar keeps the
/// whole name. Hidden files and staging copies in flight are neither.
pub(crate) fn owns_edits(name: &str) -> bool {
    let video = || sidecar_name(name).is_some_and(|sidecar| sidecar == format!("{name}.xmp"));
    !name.starts_with('.')
        && !is_staging(name)
        && (media_kind(Path::new(name)).is_some() || video())
}

/// The folder's files (never its subfolders). A folder that can't be listed is an error,
/// never "nothing there".
pub(crate) fn file_names(folder: &Path) -> std::io::Result<Vec<String>> {
    std::fs::read_dir(folder)?
        .map(|entry| {
            let entry = entry?;
            Ok((!entry.file_type()?.is_dir())
                .then(|| entry.file_name().to_string_lossy().into_owned()))
        })
        .filter_map(Result::transpose)
        .collect()
}

/// The edit files a photo's stem has in its folder once the photo itself is gone.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct EditFiles {
    /// Nothing else reads these: they follow the photo.
    pub(crate) taken: Vec<String>,
    /// Another photo of the stem still reads these: they stay, and copies go.
    pub(crate) shared: Vec<String>,
}

/// The edit files of `stem` among `names`, the folder's listing once the photos are gone.
pub(crate) fn edit_files(stem: &str, names: &[String]) -> EditFiles {
    let stem_key = key(stem);
    let owners: Vec<&String> = names.iter().filter(|name| owns_edits(name)).collect();
    let claimed = owners
        .iter()
        .any(|owner| sidecar_stem(owner).is_some_and(|other| key(&other) == stem_key));
    let another_photos_sidecar = |name: &str| {
        owners
            .iter()
            .any(|owner| sidecar_name(owner).is_some_and(|sidecar| key(&sidecar) == key(name)))
    };
    let files: Vec<String> = names
        .iter()
        .filter(|name| {
            let name_key = key(name);
            let Some(tail) = name_key.strip_prefix(&stem_key) else {
                return false;
            };
            tail == ".xmp"
                || ((VARIANT_TAIL.is_match(tail) || CONFLICT_TAIL.is_match(tail))
                    && !another_photos_sidecar(name))
        })
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if claimed {
        EditFiles {
            taken: Vec::new(),
            shared: files,
        }
    } else {
        EditFiles {
            taken: files,
            shared: Vec::new(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub trashed: Vec<PathBuf>,
    /// One line per file that stayed, naming it and why.
    pub failures: Vec<String>,
}

pub(crate) fn system_trash(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let moved = {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut context = trash::TrashContext::default();
        // Finder scripting can remove a file outright on a volume with no Trash;
        // NSFileManager refuses instead. Finder's Put Back needs NSWorkspace.recycle (#6538).
        context.set_delete_method(DeleteMethod::NsFileManager);
        context.delete(path)
    };
    #[cfg(not(target_os = "macos"))]
    let moved = trash::delete(path);
    moved
        .map(|()| crate::shared_thumbs::forget(path))
        .map_err(|error| error.to_string())
}

/// Sends `photos` to the system trash, then the edit files each one leaves unread. A
/// photo the system trash refuses goes to Maple's own under its saved folder, edit files included.
pub fn send(photos: &[PathBuf], roots: &[PathBuf]) -> Outcome {
    send_with(photos, system_trash, |photo| {
        let root = roots
            .iter()
            .filter(|root| photo.starts_with(root))
            .max_by_key(|root| root.components().count())
            .ok_or("no saved folder")?;
        crate::maple_trash::keep(photo, root).map(|_| ())
    })
}

fn send_with(
    photos: &[PathBuf],
    mut trash: impl FnMut(&Path) -> Result<(), String>,
    mut keep: impl FnMut(&Path) -> Result<(), String>,
) -> Outcome {
    let mut outcome = Outcome::default();
    let mut in_system_trash = Vec::new();
    let mut refused = Vec::new();
    let mut seen = HashSet::new();
    for photo in photos.iter().filter(|photo| seen.insert(photo.as_path())) {
        match trash(photo) {
            Ok(()) => in_system_trash.push(photo.clone()),
            Err(error) => refused.push((photo.clone(), error)),
        }
    }
    outcome.trashed.extend(in_system_trash.iter().cloned());
    let stems_by_folder = in_system_trash
        .iter()
        .filter_map(|photo| {
            let stem = sidecar_stem(&photo.file_name()?.to_string_lossy())?;
            Some((photo.parent()?.to_path_buf(), stem))
        })
        .fold(
            BTreeMap::<PathBuf, BTreeSet<String>>::new(),
            |mut folders, (folder, stem)| {
                folders.entry(folder).or_default().insert(stem);
                folders
            },
        );
    for (folder, stems) in stems_by_folder {
        let names = match file_names(&folder) {
            Ok(names) => names,
            Err(error) => {
                outcome.failures.push(format!(
                    "The edits in {} stayed: {error}",
                    display_name(&folder)
                ));
                continue;
            }
        };
        let mut handled = HashSet::new();
        for stem in stems {
            let files = edit_files(&stem, &names);
            for name in files.taken {
                if handled.insert(name.clone()) {
                    if let Err(error) = trash(&folder.join(&name)) {
                        outcome.failures.push(format!("{name}: {error}"));
                    }
                }
            }
            for name in files.shared {
                if handled.insert(name.clone()) {
                    if let Err(error) = trash_copy(&folder.join(&name), &mut trash) {
                        crate::diag::log(format!("trash: no copy of {name}: {error}"));
                    }
                }
            }
        }
    }
    // Last, so a refused photo that shares edits with one already in the system trash
    // takes them only after that one got its copy.
    for (photo, error) in refused {
        match keep(&photo) {
            Ok(()) => outcome.trashed.push(photo),
            Err(kept) => {
                crate::diag::log(format!("trash: {}: {kept}", photo.display()));
                outcome
                    .failures
                    .push(format!("{}: {error}", display_name(&photo)));
            }
        }
    }
    outcome
}

/// A same-named copy for the trash, staged beside the original so the move stays on one
/// volume. The original is never touched.
fn trash_copy(
    original: &Path,
    trash: &mut impl FnMut(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let folder = original.parent().ok_or("no folder")?;
    let name = original.file_name().ok_or("no name")?;
    let staging = tempfile::Builder::new()
        .prefix(".maple-trash-")
        .tempdir_in(folder)
        .map_err(|error| error.to_string())?;
    let copy = staging.path().join(name);
    std::fs::copy(original, &copy).map_err(|error| error.to_string())?;
    trash(&copy)
}

fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const VARIANT: &str = "IMG_1.v0f8fad5b-d9cb-469f-a165-70867728950e.xmp";
    const CONFLICT: &str = "IMG_1 (conflict from Mac).xmp";

    struct Folder {
        folder: tempfile::TempDir,
        bin: tempfile::TempDir,
    }

    impl Folder {
        fn with(names: &[&str]) -> Self {
            let folder = tempfile::tempdir().unwrap();
            for name in names {
                std::fs::write(folder.path().join(name), name).unwrap();
            }
            Self {
                folder,
                bin: tempfile::tempdir().unwrap(),
            }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        fn trash(&self, names: &[&str]) -> Outcome {
            let photos: Vec<PathBuf> = names.iter().map(|name| self.path(name)).collect();
            send_with(
                &photos,
                |path| {
                    std::fs::rename(path, self.bin.path().join(path.file_name().unwrap()))
                        .map_err(|error| error.to_string())
                },
                no_trash_of_our_own,
            )
        }

        fn left(&self) -> Vec<String> {
            sorted(file_names(self.folder.path()).unwrap())
        }

        fn binned(&self) -> Vec<String> {
            sorted(file_names(self.bin.path()).unwrap())
        }
    }

    fn no_trash_of_our_own(_: &Path) -> Result<(), String> {
        Err("no saved folder".into())
    }

    fn sorted(mut names: Vec<String>) -> Vec<String> {
        names.sort();
        names
    }

    #[test]
    fn a_photo_takes_its_sidecar_variants_and_conflict_copies() {
        let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp", VARIANT, CONFLICT, "IMG_10.xmp"]);
        let outcome = folder.trash(&["IMG_1.dng"]);
        assert!(outcome.failures.is_empty());
        assert_eq!(folder.left(), ["IMG_10.xmp"]);
        assert_eq!(
            folder.binned(),
            sorted(vec![
                "IMG_1.dng".into(),
                "IMG_1.xmp".into(),
                VARIANT.into(),
                CONFLICT.into()
            ])
        );
    }

    #[test]
    fn edits_another_photo_still_reads_stay_and_the_trash_gets_copies() {
        let folder = Folder::with(&["IMG_1.dng", "IMG_1.jpg", "IMG_1.xmp", VARIANT]);
        let outcome = folder.trash(&["IMG_1.jpg"]);
        assert!(outcome.failures.is_empty());
        assert_eq!(
            folder.left(),
            sorted(vec!["IMG_1.dng".into(), "IMG_1.xmp".into(), VARIANT.into()])
        );
        assert_eq!(
            folder.binned(),
            sorted(vec!["IMG_1.jpg".into(), "IMG_1.xmp".into(), VARIANT.into()])
        );
        assert_eq!(
            std::fs::read_to_string(folder.path("IMG_1.xmp")).unwrap(),
            "IMG_1.xmp"
        );
    }

    #[test]
    fn a_pair_trashed_together_takes_the_one_sidecar_once() {
        let folder = Folder::with(&["IMG_1.dng", "IMG_1.jpg", "IMG_1.xmp"]);
        let outcome = folder.trash(&["IMG_1.dng", "IMG_1.jpg"]);
        assert!(outcome.failures.is_empty());
        assert_eq!(outcome.trashed.len(), 2);
        assert!(folder.left().is_empty());
        assert_eq!(folder.binned().len(), 3);
    }

    #[test]
    fn a_photo_the_trash_refuses_keeps_its_edits() {
        let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp", "IMG_2.dng", "IMG_2.xmp"]);
        let photos = [folder.path("IMG_1.dng"), folder.path("IMG_2.dng")];
        let refusing = |path: &Path| {
            if path.file_name().unwrap() == "IMG_1.dng" {
                return Err("no trash on this volume".into());
            }
            std::fs::rename(path, folder.bin.path().join(path.file_name().unwrap()))
                .map_err(|error| error.to_string())
        };
        let outcome = send_with(&photos, refusing, no_trash_of_our_own);
        assert_eq!(outcome.trashed, [folder.path("IMG_2.dng")]);
        assert_eq!(outcome.failures, ["IMG_1.dng: no trash on this volume"]);
        assert_eq!(folder.left(), ["IMG_1.dng", "IMG_1.xmp"]);
    }

    #[test]
    fn a_pair_split_between_the_two_trashes_both_keep_their_edits() {
        let folder = Folder::with(&["IMG_1.dng", "IMG_1.jpg", "IMG_1.xmp"]);
        let outcome = send_with(
            &[folder.path("IMG_1.dng"), folder.path("IMG_1.jpg")],
            |path| {
                if path.extension().unwrap() == "jpg" {
                    return Err("no trash on this volume".into());
                }
                std::fs::rename(path, folder.bin.path().join(path.file_name().unwrap()))
                    .map_err(|error| error.to_string())
            },
            |photo| crate::maple_trash::keep(photo, folder.folder.path()).map(|_| ()),
        );
        assert_eq!(outcome.trashed.len(), 2);
        assert!(folder.left().is_empty());
        assert_eq!(folder.binned(), ["IMG_1.dng", "IMG_1.xmp"]);
        let kept = crate::maple_trash::folder_of(folder.folder.path());
        assert_eq!(
            sorted(file_names(&kept).unwrap()),
            ["IMG_1.jpg", "IMG_1.jpg.origpath", "IMG_1.xmp"]
        );
    }

    #[test]
    fn a_photo_the_system_trash_refuses_goes_to_maples_own_with_its_edits() {
        let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp", "IMG_1.jpg"]);
        let outcome = send_with(
            &[folder.path("IMG_1.dng")],
            |_| Err("no trash on this volume".into()),
            |photo| crate::maple_trash::keep(photo, folder.folder.path()).map(|_| ()),
        );
        assert_eq!(outcome.trashed, [folder.path("IMG_1.dng")]);
        assert!(outcome.failures.is_empty());
        assert_eq!(folder.left(), ["IMG_1.jpg", "IMG_1.xmp"]);
        let kept = crate::maple_trash::folder_of(folder.folder.path());
        assert_eq!(
            sorted(file_names(&kept).unwrap()),
            ["IMG_1.dng", "IMG_1.dng.origpath", "IMG_1.xmp"]
        );
    }

    #[test]
    fn another_photos_own_sidecar_is_not_a_conflict_copy() {
        let folder = Folder::with(&[
            "IMG_1.dng",
            "IMG_1.xmp",
            "IMG_1 (conflict from Mac).dng",
            CONFLICT,
        ]);
        folder.trash(&["IMG_1.dng"]);
        assert_eq!(
            folder.left(),
            sorted(vec![
                "IMG_1 (conflict from Mac).dng".into(),
                CONFLICT.into()
            ])
        );
    }

    #[test]
    fn another_photos_own_sidecar_is_not_a_workflow_variant() {
        let named_like_a_variant = VARIANT.replace(".xmp", ".dng");
        let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp", &named_like_a_variant, VARIANT]);
        folder.trash(&["IMG_1.dng"]);
        assert_eq!(
            folder.left(),
            sorted(vec![named_like_a_variant, VARIANT.into()])
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sidecars_that_differ_only_by_case_both_follow_their_photos() {
        let folder = Folder::with(&["A.dng", "A.xmp", "a.tif", "a.xmp"]);
        folder.trash(&["A.dng", "a.tif"]);
        assert!(folder.left().is_empty());
        assert_eq!(folder.binned().len(), 4);
    }

    #[test]
    fn unrelated_files_of_the_same_name_do_not_keep_the_edits() {
        let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp", "IMG_1.txt", ".IMG_1.jpg"]);
        folder.trash(&["IMG_1.dng"]);
        assert_eq!(folder.left(), [".IMG_1.jpg", "IMG_1.txt"]);
    }

    #[test]
    fn a_video_owns_the_sidecar_that_keeps_its_whole_name() {
        let folder = Folder::with(&["clip.mov", "clip.mov.xmp", "clip.mov.jpg"]);
        folder.trash(&["clip.mov.jpg"]);
        assert_eq!(folder.left(), ["clip.mov", "clip.mov.xmp"]);
        assert_eq!(folder.binned(), ["clip.mov.jpg", "clip.mov.xmp"]);
    }

    #[test]
    fn a_photo_that_differs_only_by_case_keeps_the_sidecar_the_grid_pairs_it_with() {
        let folder = Folder::with(&["A.dng", "A.XMP", "a.tif"]);
        let outcome = folder.trash(&["A.dng"]);
        assert!(outcome.failures.is_empty());
        assert_eq!(folder.left(), ["A.XMP", "a.tif"]);
        assert_eq!(folder.binned(), ["A.XMP", "A.dng"]);
    }
}
