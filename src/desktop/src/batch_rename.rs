//! Batch rename's rules, as the Mac's `BatchRenameViewModel`: every chosen photo's new
//! name is rendered from one template by raw-core, a name that would change a photo's
//! extension blocks the whole batch, and the renames run one after another so each
//! collision is settled against what the one before left on disk.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use raw_core::filename::{render_filename, RenderInputs, SequenceOptions};

use crate::{
    folder_menu::name_of,
    photo_naming::extension_changed,
    relocate::{relocate, Collision, Refused, Transfer},
};

pub(crate) const DEFAULT_TEMPLATE: &str = "{original}.{ext}";
/// The template has no way to spell a literal brace, so tokens come from buttons.
pub(crate) const TOKENS: [&str; 4] = ["{original}", "{n}", "{date:%Y-%m-%d}", "{ext}"];
pub(crate) const EXTENSION_ERROR: &str =
    "Keep the original photo extension in the rename template (for example, .{ext}).";
pub(crate) const STILL_SAVING: &str = "This photo is still saving. Try again in a moment.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    KeepBoth,
    Skip,
    Replace,
}

impl Choice {
    pub(crate) const ALL: [Choice; 3] = [Choice::KeepBoth, Choice::Skip, Choice::Replace];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Choice::KeepBoth => "Keep Both (auto-number)",
            Choice::Skip => "Skip",
            Choice::Replace => "Replace",
        }
    }

    fn collision(self) -> Collision {
        match self {
            Choice::KeepBoth => Collision::AutoSuffix,
            Choice::Skip => Collision::Fail,
            Choice::Replace => Collision::Replace,
        }
    }
}

/// The EXIF capture time of each photo that has one, for `{date:…}`.
pub(crate) type Dates = HashMap<PathBuf, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Planned {
    pub old: String,
    pub new: Option<String>,
    pub error: Option<String>,
    /// An earlier photo in the batch already renders to this name.
    pub duplicate: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Renamed(String),
    Skipped(String),
    Failed(String),
}

impl Outcome {
    pub(crate) fn line(&self) -> String {
        match self {
            Outcome::Renamed(name) => name.clone(),
            Outcome::Skipped(reason) => format!("Skipped \u{2014} {reason}"),
            Outcome::Failed(reason) => format!("Failed \u{2014} {reason}"),
        }
    }
}

pub(crate) fn uses_dates(template: &str) -> bool {
    template.contains("{date:")
}

fn stem_and_extension(name: &str) -> (&str, &str) {
    match Path::new(name).extension().and_then(|found| found.to_str()) {
        Some(found) => (&name[..name.len() - found.len() - 1], found),
        None => (name, ""),
    }
}

pub(crate) fn plan(
    photos: &[PathBuf],
    template: &str,
    sequence: SequenceOptions,
    dates: &Dates,
) -> Vec<Planned> {
    let mut seen = HashSet::new();
    photos
        .iter()
        .zip(0u64..)
        .map(|(photo, index)| {
            let old = name_of(photo);
            let (original_stem, ext) = stem_and_extension(&old);
            let inputs = RenderInputs {
                original_stem,
                ext,
                index,
                captured_at: dates.get(photo).map(String::as_str),
            };
            match render_filename(template, &inputs, &sequence) {
                Ok(new) => Planned {
                    duplicate: !seen.insert(new.clone()),
                    error: extension_changed(&old, &new).then(|| EXTENSION_ERROR.to_owned()),
                    new: Some(new),
                    old,
                },
                Err(refused) => Planned {
                    old,
                    new: None,
                    error: Some(refused.to_string()),
                    duplicate: false,
                },
            }
        })
        .collect()
}

pub(crate) fn changes_an_extension(planned: &[Planned]) -> bool {
    planned.iter().any(|item| {
        item.new
            .as_deref()
            .is_some_and(|new| extension_changed(&item.old, new))
    })
}

pub(crate) fn can_apply(planned: &[Planned]) -> bool {
    !changes_an_extension(planned)
        && planned
            .iter()
            .any(|item| item.new.is_some() && item.error.is_none())
}

fn rename(photo: &Path, item: &Planned, choice: Choice, held: &HashSet<PathBuf>) -> Outcome {
    let new = match (&item.new, &item.error) {
        (Some(new), None) => new,
        (_, error) => {
            return Outcome::Failed(error.clone().unwrap_or_else(|| "No rendered name.".into()))
        }
    };
    if *new == item.old {
        return Outcome::Renamed(new.clone());
    }
    if held.contains(photo) {
        return Outcome::Failed(STILL_SAVING.to_owned());
    }
    let Some(folder) = photo.parent() else {
        return Outcome::Failed("This photo has no folder.".to_owned());
    };
    match relocate(photo, folder, Some(new), Transfer::Move, choice.collision()) {
        Ok(renamed) => Outcome::Renamed(name_of(&renamed.photo)),
        Err(Refused::Taken(_)) if choice == Choice::Skip => {
            Outcome::Skipped("A file with that name already exists.".to_owned())
        }
        Err(refused) => Outcome::Failed(refused.to_string()),
    }
}

/// One line per photo, in order. `held` are photos whose edits are still being saved.
pub(crate) fn apply(
    photos: &[PathBuf],
    planned: &[Planned],
    choice: Choice,
    held: &HashSet<PathBuf>,
) -> Vec<(String, Outcome)> {
    let unsafe_extension = changes_an_extension(planned);
    photos
        .iter()
        .zip(planned)
        .map(|(photo, item)| {
            let outcome = if unsafe_extension {
                Outcome::Failed(EXTENSION_ERROR.to_owned())
            } else {
                rename(photo, item, choice, held)
            };
            (item.old.clone(), outcome)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const COUNTED: SequenceOptions = SequenceOptions {
        start: 1,
        pad_width: 0,
    };

    fn photos(root: &Path, names: &[&str]) -> Vec<PathBuf> {
        names
            .iter()
            .map(|name| {
                let photo = root.join(name);
                fs::write(&photo, name.as_bytes()).unwrap();
                photo
            })
            .collect()
    }

    fn new_names(planned: &[Planned]) -> Vec<&str> {
        planned
            .iter()
            .map(|item| item.new.as_deref().unwrap_or("-"))
            .collect()
    }

    fn renamed(results: &[(String, Outcome)]) -> Vec<String> {
        results
            .iter()
            .filter_map(|(_, outcome)| match outcome {
                Outcome::Renamed(name) => Some(name.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_default_template_keeps_every_name() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.jpg", "b.dng"]);
        let planned = plan(&photos, DEFAULT_TEMPLATE, COUNTED, &Dates::new());
        assert_eq!(new_names(&planned), ["a.jpg", "b.dng"]);
        assert!(can_apply(&planned));
    }

    #[test]
    fn a_template_that_drops_or_changes_the_extension_renames_nothing() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.jpg", "b.jpg"]);
        let planned = plan(&photos, "qa-{n}", COUNTED, &Dates::new());
        assert_eq!(new_names(&planned), ["qa-1", "qa-2"]);
        assert!(planned
            .iter()
            .all(|item| item.error.as_deref() == Some(EXTENSION_ERROR)));
        assert!(!can_apply(&planned));
        let results = apply(&photos, &planned, Choice::KeepBoth, &HashSet::new());
        assert!(results
            .iter()
            .all(|(_, outcome)| *outcome == Outcome::Failed(EXTENSION_ERROR.to_owned())));
        assert!(photos.iter().all(|photo| photo.exists()));
        assert!(!can_apply(&plan(
            &photos[..1],
            "renamed.png",
            COUNTED,
            &Dates::new()
        )));
    }

    #[test]
    fn names_that_repeat_inside_the_batch_are_flagged() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.dng", "b.dng", "c.dng"]);
        let planned = plan(&photos, "vacation.{ext}", COUNTED, &Dates::new());
        let duplicates: Vec<bool> = planned.iter().map(|item| item.duplicate).collect();
        assert_eq!(duplicates, [false, true, true]);
    }

    #[test]
    fn the_sequence_counts_from_the_start_with_padding() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.dng", "b.dng", "c.dng"]);
        let padded = SequenceOptions {
            start: 1,
            pad_width: 3,
        };
        let planned = plan(&photos, "IMG_{n}.{ext}", padded, &Dates::new());
        assert_eq!(
            new_names(&planned),
            ["IMG_001.dng", "IMG_002.dng", "IMG_003.dng"]
        );
    }

    #[test]
    fn the_date_token_reads_the_capture_time_of_each_photo() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.dng"]);
        let dates: Dates = [(photos[0].clone(), "2024:01:02 03:04:05".to_owned())].into();
        let planned = plan(&photos, "{date:%Y-%m-%d}_{original}.{ext}", COUNTED, &dates);
        assert_eq!(new_names(&planned), ["2024-01-02_a.dng"]);
        assert!(uses_dates("{date:%Y}.{ext}") && !uses_dates(DEFAULT_TEMPLATE));
    }

    #[test]
    fn keep_both_numbers_each_photo_against_the_one_before() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.dng", "b.dng", "c.dng"]);
        let planned = plan(&photos, "vacation.{ext}", COUNTED, &Dates::new());
        let results = apply(&photos, &planned, Choice::KeepBoth, &HashSet::new());
        let names = renamed(&results);
        assert_eq!(names.len(), 3);
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), 3);
        assert!(names.contains(&"vacation.dng".to_owned()));
        assert!(names.iter().all(|name| root.path().join(name).exists()));
        assert!(photos.iter().all(|photo| !photo.exists()));
    }

    #[test]
    fn skip_leaves_the_photo_whose_name_is_taken() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.dng", "b.dng"]);
        let planned = plan(&photos, "vacation.{ext}", COUNTED, &Dates::new());
        let results = apply(&photos, &planned, Choice::Skip, &HashSet::new());
        assert_eq!(results[0].1, Outcome::Renamed("vacation.dng".to_owned()));
        assert!(matches!(results[1].1, Outcome::Skipped(_)));
        assert_eq!(fs::read(&photos[1]).unwrap(), b"b.dng");
    }

    #[test]
    fn replace_takes_the_name_from_the_photo_that_had_it() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.dng", "b.dng"]);
        let planned = plan(&photos[..1], "b.{ext}", COUNTED, &Dates::new());
        let results = apply(&photos[..1], &planned, Choice::Replace, &HashSet::new());
        assert_eq!(results[0].1, Outcome::Renamed("b.dng".to_owned()));
        assert_eq!(fs::read(&photos[1]).unwrap(), b"a.dng");
        assert!(!photos[0].exists());
    }

    #[test]
    fn the_preview_is_what_lands_on_disk() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.dng", "b.dng"]);
        let planned = plan(&photos, "{original}_renamed.{ext}", COUNTED, &Dates::new());
        let results = apply(&photos, &planned, Choice::KeepBoth, &HashSet::new());
        assert_eq!(renamed(&results), new_names(&planned));
    }

    #[test]
    fn a_photo_still_saving_its_edits_is_left_alone() {
        let root = tempfile::tempdir().unwrap();
        let photos = photos(root.path(), &["a.dng", "b.dng"]);
        let planned = plan(&photos, "x_{original}.{ext}", COUNTED, &Dates::new());
        let held: HashSet<PathBuf> = [photos[0].clone()].into();
        let results = apply(&photos, &planned, Choice::KeepBoth, &held);
        assert_eq!(results[0].1, Outcome::Failed(STILL_SAVING.to_owned()));
        assert_eq!(results[1].1, Outcome::Renamed("x_b.dng".to_owned()));
        assert!(photos[0].exists());
        assert_eq!(
            Outcome::Skipped("taken".into()).line(),
            "Skipped \u{2014} taken"
        );
    }
}
