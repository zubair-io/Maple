use std::{fs, path::PathBuf};

use super::*;

const VARIANT: &str = "IMG_1.v0f8fad5b-d9cb-469f-a165-70867728950e.xmp";

struct Folder(tempfile::TempDir);

impl Folder {
    fn with(names: &[&str]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        for name in names {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name).unwrap();
        }
        Self(folder)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn rename(&self, from: &str, to: &str) -> Result<Relocated, Refused> {
        relocate(
            &self.path(from),
            self.0.path(),
            Some(to),
            Transfer::Move,
            Collision::Fail,
        )
    }

    fn names(&self) -> Vec<String> {
        let mut names = file_names(self.0.path()).unwrap();
        names.sort();
        names
    }

    fn holds(&self, name: &str, content: &str) -> bool {
        fs::read_to_string(self.path(name)).is_ok_and(|found| found == content)
    }
}

#[test]
fn a_rename_takes_the_sidecar_the_variants_and_the_conflict_copies() {
    let folder = Folder::with(&[
        "IMG_1.dng",
        "IMG_1.xmp",
        VARIANT,
        "IMG_1 (conflict from Mac).xmp",
        "IMG_10.xmp",
    ]);
    let renamed = folder.rename("IMG_1.dng", "Beach.dng").unwrap();
    assert_eq!(renamed.photo, folder.path("Beach.dng"));
    assert!(renamed.left_behind.is_empty());
    assert_eq!(
        folder.names(),
        [
            "Beach (conflict from Mac).xmp",
            "Beach.dng",
            "Beach.v0f8fad5b-d9cb-469f-a165-70867728950e.xmp",
            "Beach.xmp",
            "IMG_10.xmp",
        ]
    );
    assert!(folder.holds("Beach.xmp", "IMG_1.xmp"));
    assert!(folder.holds("Beach.dng", "IMG_1.dng"));
}

#[test]
fn a_sidecar_another_photo_reads_is_copied_and_the_copy_is_its_own_file() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.jpg", "IMG_1.xmp"]);
    folder.rename("IMG_1.dng", "IMG_2.dng").unwrap();
    assert_eq!(
        folder.names(),
        ["IMG_1.jpg", "IMG_1.xmp", "IMG_2.dng", "IMG_2.xmp"]
    );
    fs::write(folder.path("IMG_2.xmp"), "edited").unwrap();
    assert!(folder.holds("IMG_1.xmp", "IMG_1.xmp"));
}

#[test]
fn a_taken_name_refuses_and_changes_nothing() {
    let taken_photo = Folder::with(&["IMG_1.dng", "IMG_1.xmp", "IMG_2.dng"]);
    assert!(matches!(
        taken_photo.rename("IMG_1.dng", "IMG_2.dng"),
        Err(Refused::Taken(name)) if name == "IMG_2.dng"
    ));
    assert_eq!(taken_photo.names(), ["IMG_1.dng", "IMG_1.xmp", "IMG_2.dng"]);

    let taken_sidecar = Folder::with(&["IMG_1.dng", "IMG_1.xmp", "IMG_2.xmp"]);
    assert!(matches!(
        taken_sidecar.rename("IMG_1.dng", "IMG_2.dng"),
        Err(Refused::Taken(name)) if name == "IMG_2.xmp"
    ));
    assert_eq!(
        taken_sidecar.names(),
        ["IMG_1.dng", "IMG_1.xmp", "IMG_2.xmp"]
    );

    let orphan_edits = Folder::with(&["IMG_1.dng", "IMG_2 (conflict from Mac).xmp"]);
    assert!(matches!(
        orphan_edits.rename("IMG_1.dng", "IMG_2.dng"),
        Err(Refused::Taken(_))
    ));
    assert_eq!(
        orphan_edits.names(),
        ["IMG_1.dng", "IMG_2 (conflict from Mac).xmp"]
    );
}

#[test]
fn an_edit_file_that_cannot_land_withdraws_the_ones_that_did() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp", VARIANT, "IMG_2.late.xmp"]);
    let edit = |from: &str, to: &str| Edit {
        from: folder.path(from),
        to: folder.path(to),
        stays: false,
        joins: false,
        replaces: false,
    };
    let plan = Plan {
        target: folder.path("IMG_2.dng"),
        displaces: false,
        edits: vec![
            edit("IMG_1.xmp", "IMG_2.xmp"),
            edit(VARIANT, "IMG_2.late.xmp"),
        ],
        stale: None,
    };
    let refused = carry(&folder.path("IMG_1.dng"), Transfer::Move, &plan);
    assert!(matches!(refused, Err(Refused::Taken(name)) if name == "IMG_2.late.xmp"));
    assert_eq!(
        folder.names(),
        ["IMG_1.dng", VARIANT, "IMG_1.xmp", "IMG_2.late.xmp"]
    );
    assert!(folder.holds("IMG_2.late.xmp", "IMG_2.late.xmp"));
}

#[test]
fn a_name_that_cannot_be_a_file_name_is_refused() {
    let folder = Folder::with(&["IMG_1.dng"]);
    for name in ["../IMG_1.dng", "a/b.dng", ".hidden.dng", "CON"] {
        assert!(
            matches!(
                folder.rename("IMG_1.dng", name),
                Err(Refused::InvalidName(_))
            ),
            "{name}"
        );
    }
    assert!(matches!(
        folder.rename("IMG_1.dng", "IMG_1.dng"),
        Err(Refused::SameFile)
    ));
    assert!(matches!(
        folder.rename("gone.dng", "IMG_2.dng"),
        Err(Refused::Missing(_))
    ));
    assert_eq!(folder.names(), ["IMG_1.dng"]);
}

#[test]
fn edits_cannot_follow_a_name_with_no_extension() {
    let edited = Folder::with(&["IMG_1.dng", "IMG_1.xmp"]);
    assert!(matches!(
        edited.rename("IMG_1.dng", "IMG_1"),
        Err(Refused::Failed(_))
    ));
    assert_eq!(edited.names(), ["IMG_1.dng", "IMG_1.xmp"]);

    let plain = Folder::with(&["IMG_1.dng"]);
    plain.rename("IMG_1.dng", "IMG_1").unwrap();
    assert_eq!(plain.names(), ["IMG_1"]);
}

#[test]
fn a_move_to_another_folder_keeps_the_name_and_brings_the_edits() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.xmp", "Album/IMG_9.dng"]);
    let moved = relocate(
        &folder.path("IMG_1.dng"),
        &folder.path("Album"),
        None,
        Transfer::Move,
        Collision::Fail,
    )
    .unwrap();
    assert_eq!(moved.photo, folder.path("Album").join("IMG_1.dng"));
    assert!(folder.names().is_empty());
    assert!(folder.holds("Album/IMG_1.xmp", "IMG_1.xmp"));
}

#[test]
fn a_copy_keeps_the_originals_modified_time() {
    let folder = Folder::with(&["IMG_1.dng", "IMG_1.jpg", "IMG_1.xmp"]);
    let long_ago = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    fs::File::options()
        .write(true)
        .open(folder.path("IMG_1.xmp"))
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    folder.rename("IMG_1.dng", "IMG_2.dng").unwrap();
    let copied = fs::metadata(folder.path("IMG_2.xmp")).unwrap();
    assert_eq!(copied.modified().unwrap(), long_ago);
}

#[test]
fn a_tail_keeps_the_spelling_the_file_has() {
    assert_eq!(
        tail_of("IMG_1 (conflict from Mac).XMP", "img_1"),
        Some(" (conflict from Mac).XMP")
    );
    assert_eq!(tail_of("IMG_10.xmp", "IMG_2"), None);
}

#[test]
fn an_identical_sidecar_spelled_in_another_case_is_joined_where_it_is() {
    let root = tempfile::tempdir().unwrap();
    let (from, into) = (root.path().join("from"), root.path().join("into"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&into).unwrap();
    fs::write(from.join("IMG_1.dng"), b"raw").unwrap();
    fs::write(from.join("IMG_1.xmp"), b"edits").unwrap();
    fs::write(into.join("IMG_1.XMP"), b"edits").unwrap();
    let moved = relocate(
        &from.join("IMG_1.dng"),
        &into,
        None,
        Transfer::Move,
        Collision::Fail,
    )
    .unwrap();
    assert!(moved.left_behind.is_empty(), "{:?}", moved.left_behind);
    assert!(!from.join("IMG_1.xmp").exists());
    assert_eq!(fs::read(into.join("IMG_1.XMP")).unwrap(), b"edits");
    assert!(into.join("IMG_1.dng").is_file());
}
