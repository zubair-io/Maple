use std::{cell::Cell, collections::HashMap, fs};

use serde::Deserialize;

use super::*;

const CORPUS: &str = include_str!("../../../../test-fixtures/file-operations/cases.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Seen {
    filename: String,
    size: u64,
    date_time_original: Option<String>,
    camera_serial: Option<String>,
}

#[derive(Deserialize)]
struct Sides {
    missing: Vec<Seen>,
    new: Vec<Seen>,
}

#[derive(Deserialize)]
struct Pair {
    missing: String,
    new: String,
}

#[derive(Deserialize)]
struct Expected {
    #[serde(default)]
    matches: Vec<Pair>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    kind: String,
    platforms: Option<Vec<String>>,
    reconcile: Option<Sides>,
    expected: serde_json::Value,
}

#[derive(Deserialize)]
struct Corpus {
    cases: Vec<Case>,
}

/// An unreadable capture time keeps a photo out of matching, as the live reader does.
fn candidates(side: Vec<Seen>) -> Vec<Candidate> {
    side.into_iter()
        .filter_map(|seen| {
            Some(Candidate {
                name: seen.filename,
                fingerprint: Fingerprint {
                    size: seen.size,
                    captured_at: seen.date_time_original?,
                    serial: seen.camera_serial,
                },
            })
        })
        .collect()
}

#[test]
fn the_shared_corpus_matches_as_every_other_runner_does() {
    let corpus: Corpus = serde_json::from_str(CORPUS).unwrap();
    let cases: Vec<Case> = corpus
        .cases
        .into_iter()
        .filter(|case| case.kind == "rename-reconcile")
        .filter(|case| {
            case.platforms
                .as_ref()
                .is_none_or(|platforms| platforms.iter().any(|platform| platform == "desktop"))
        })
        .collect();
    assert!(
        cases.len() >= 5,
        "the corpus lost its rename-reconcile cases"
    );
    for case in cases {
        let sides = case.reconcile.expect(&case.name);
        let expected: Expected = serde_json::from_value(case.expected).expect(&case.name);
        let wanted: Vec<(String, String)> = expected
            .matches
            .into_iter()
            .map(|pair| (pair.missing, pair.new))
            .collect();
        assert_eq!(
            matches(&candidates(sides.missing), &candidates(sides.new)),
            wanted,
            "{}",
            case.name
        );
    }
}

struct Folder {
    folder: tempfile::TempDir,
    cache: tempfile::TempDir,
    reads: Cell<usize>,
}

impl Folder {
    fn with(names: &[&str]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        for name in names {
            fs::write(folder.path().join(name), name).unwrap();
        }
        Self {
            folder,
            cache: tempfile::tempdir().unwrap(),
            reads: Cell::new(0),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn rename(&self, from: &str, to: &str) {
        fs::rename(self.path(from), self.path(to)).unwrap();
    }

    fn names(&self) -> Vec<String> {
        let mut names = file_names(self.folder.path()).unwrap();
        names.sort();
        names
    }

    /// A scan whose photos were each taken at the time `taken` gives for their bytes.
    fn scan(&self, taken: &HashMap<&str, &str>) -> Vec<(String, String)> {
        let listed: Vec<Listed> = self
            .names()
            .into_iter()
            .filter(|name| crate::library::media_kind(Path::new(name)).is_some())
            .map(|name| Listed {
                size: fs::metadata(self.path(&name)).unwrap().len(),
                modified_ns: 1,
                name,
            })
            .collect();
        let index = index_path(self.cache.path(), self.folder.path());
        reconcile(self.folder.path(), &listed, &index, |photo| {
            self.reads.set(self.reads.get() + 1);
            let bytes = fs::read_to_string(photo).ok()?;
            taken.get(bytes.as_str()).map(|time| (*time).to_owned())
        })
    }
}

fn taken() -> HashMap<&'static str, &'static str> {
    HashMap::from([
        ("IMG_1.dng", "2026:01:01 10:00:00"),
        ("IMG_2.dng", "2026:01:01 10:00:05"),
        ("IMG_1.jpg", "2026:01:01 10:00:00"),
    ])
}

const VARIANT: &str = "IMG_1.v0f8fad5b-d9cb-469f-a165-70867728950e.xmp";

#[test]
fn a_renamed_photo_gets_its_sidecar_variants_and_conflict_copies() {
    let folder = Folder::with(&[
        "IMG_1.dng",
        "IMG_1.xmp",
        VARIANT,
        "IMG_1 (conflict from Mac).xmp",
        "IMG_2.dng",
        "IMG_2.xmp",
    ]);
    assert!(folder.scan(&taken()).is_empty());
    folder.rename("IMG_1.dng", "Beach.dng");
    assert_eq!(
        folder.scan(&taken()),
        [("IMG_1.dng".to_owned(), "Beach.dng".to_owned())]
    );
    assert_eq!(
        folder.names(),
        [
            "Beach (conflict from Mac).xmp",
            "Beach.dng",
            "Beach.v0f8fad5b-d9cb-469f-a165-70867728950e.xmp",
            "Beach.xmp",
            "IMG_2.dng",
            "IMG_2.xmp",
        ]
    );
    assert!(folder.scan(&taken()).is_empty());
}

#[test]
fn a_sidecar_the_other_half_of_a_pair_still_reads_is_copied() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.jpg", "IMG_1.xmp"]);
    folder.scan(&taken());
    folder.rename("IMG_1.dng", "Beach.dng");
    assert_eq!(folder.scan(&taken()).len(), 1);
    assert_eq!(
        folder.names(),
        ["Beach.dng", "Beach.xmp", "IMG_1.jpg", "IMG_1.xmp"]
    );
}

#[test]
fn both_halves_of_a_pair_renamed_apart_each_get_the_edits() {
    let taken = HashMap::from([
        ("IMG_1.dng", "2026:01:01 10:00:00"),
        ("IMG_1.jpeg", "2026:01:01 10:00:00"),
    ]);
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.jpeg", "IMG_1.xmp", VARIANT]);
    folder.scan(&taken);
    folder.rename("IMG_1.dng", "Beach.dng");
    folder.rename("IMG_1.jpeg", "Shore.jpeg");
    assert_eq!(folder.scan(&taken).len(), 2);
    assert_eq!(
        folder.names(),
        [
            "Beach.dng",
            "Beach.v0f8fad5b-d9cb-469f-a165-70867728950e.xmp",
            "Beach.xmp",
            "Shore.jpeg",
            "Shore.v0f8fad5b-d9cb-469f-a165-70867728950e.xmp",
            "Shore.xmp",
        ]
    );
}

#[test]
fn edits_already_at_the_new_name_are_never_replaced() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp"]);
    folder.scan(&taken());
    folder.rename("IMG_1.dng", "Beach.dng");
    fs::write(folder.path("Beach.xmp"), "other edits").unwrap();
    assert!(folder.scan(&taken()).is_empty());
    assert_eq!(folder.names(), ["Beach.dng", "Beach.xmp", "IMG_1.xmp"]);
    assert_eq!(
        fs::read_to_string(folder.path("Beach.xmp")).unwrap(),
        "other edits"
    );
}

#[test]
fn the_same_edits_already_at_the_new_name_are_joined() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp"]);
    folder.scan(&taken());
    folder.rename("IMG_1.dng", "Beach.dng");
    fs::copy(folder.path("IMG_1.xmp"), folder.path("Beach.xmp")).unwrap();
    assert_eq!(folder.scan(&taken()).len(), 1);
    assert_eq!(folder.names(), ["Beach.dng", "Beach.xmp"]);
}

#[test]
fn a_photo_with_no_edits_or_only_a_new_extension_moves_nothing() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_2.dng", "IMG_2.xmp"]);
    folder.scan(&taken());
    folder.rename("IMG_1.dng", "Beach.dng");
    folder.rename("IMG_2.dng", "IMG_2.DNG");
    assert!(folder.scan(&taken()).is_empty());
    assert_eq!(folder.names(), ["Beach.dng", "IMG_2.DNG", "IMG_2.xmp"]);
}

#[test]
fn two_photos_that_could_each_be_the_missing_one_decline() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp"]);
    folder.scan(&taken());
    folder.rename("IMG_1.dng", "Beach.dng");
    fs::copy(folder.path("Beach.dng"), folder.path("Shore.dng")).unwrap();
    assert!(folder.scan(&taken()).is_empty());
    assert_eq!(folder.names(), ["Beach.dng", "IMG_1.xmp", "Shore.dng"]);
}

#[test]
fn a_new_photo_of_another_size_is_never_read_for_matching() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp"]);
    folder.scan(&taken());
    fs::remove_file(folder.path("IMG_1.dng")).unwrap();
    fs::write(
        folder.path("Import.dng"),
        "a longer file than the missing one",
    )
    .unwrap();
    let before = folder.reads.get();
    assert!(folder.scan(&taken()).is_empty());
    assert_eq!(folder.reads.get(), before + 1, "read once, to remember it");
    assert_eq!(folder.names(), ["IMG_1.xmp", "Import.dng"]);
}

#[test]
fn an_unchanged_photo_is_read_once_even_when_it_has_no_capture_time() {
    let folder = Folder::with(&["IMG_1.dng", "scan.dng"]);
    folder.scan(&taken());
    assert_eq!(folder.reads.get(), 2);
    folder.scan(&taken());
    assert_eq!(folder.reads.get(), 2);
}

#[test]
fn a_first_scan_reads_no_more_than_the_warm_up_and_the_next_one_goes_on() {
    let names: Vec<String> = (0..WARM_UP + 5)
        .map(|index| format!("{index:04}.dng"))
        .collect();
    let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
    let folder = Folder::with(&borrowed);
    folder.scan(&taken());
    assert_eq!(folder.reads.get(), WARM_UP);
    folder.scan(&taken());
    assert_eq!(folder.reads.get(), WARM_UP + 5);
}

#[test]
fn each_folder_keeps_its_own_index() {
    let cache = Path::new("/cache");
    assert_ne!(
        index_path(cache, Path::new("/photos/a")),
        index_path(cache, Path::new("/photos/b"))
    );
    assert_eq!(
        index_path(cache, Path::new("/photos/a")),
        index_path(cache, Path::new("/photos/a"))
    );
}
