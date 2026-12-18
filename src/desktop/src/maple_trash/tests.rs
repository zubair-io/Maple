use std::{fs, path::PathBuf, time::Duration};

use super::*;

struct Library(tempfile::TempDir);

impl Library {
    fn with(names: &[&str]) -> Self {
        let root = tempfile::tempdir().unwrap();
        for name in names {
            let path = root.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name).unwrap();
        }
        Self(root)
    }

    fn root(&self) -> &Path {
        self.0.path()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root().join(name)
    }

    fn trashed(&self, name: &str) -> PathBuf {
        folder_of(self.root()).join(name)
    }

    fn keep(&self, name: &str) -> PathBuf {
        keep(&self.path(name), self.root()).unwrap()
    }

    fn date(&self, name: &str, day: &str) {
        let item = self.trashed(name);
        unmark(&item);
        mark(&item, Day::parse(day).unwrap());
    }

    fn listed(&self) -> Vec<String> {
        list(self.root())
            .iter()
            .map(|item| item.original.to_string_lossy().replace('\\', "/"))
            .collect()
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let mut names = file_names(&self.path(folder)).unwrap();
        names.retain(|name| !origin::is_record(name));
        names.sort();
        names
    }
}

fn today() -> Day {
    Day::parse("2026-12-17").unwrap()
}

#[test]
fn a_photo_lands_under_its_own_path_with_its_edits_and_a_dated_marker() {
    let library = Library::with(&["2025/Maui/IMG_1.dng", "2025/Maui/IMG_1.xmp"]);
    let kept = library.keep("2025/Maui/IMG_1.dng");
    assert_eq!(kept, library.trashed("2025/Maui/IMG_1.dng"));
    assert!(library.names("2025/Maui").is_empty());
    assert_eq!(
        library.names(".maple/trash/2025/Maui"),
        ["IMG_1.dng", "IMG_1.xmp"]
    );
    assert_eq!(library.listed(), ["2025/Maui/IMG_1.dng"]);
    assert_eq!(list(library.root())[0].day, Some(Day::today()));
}

#[test]
fn a_sidecar_another_photo_still_reads_stays_and_the_trash_gets_a_copy() {
    let library = Library::with(&["IMG_1.dng", "IMG_1.jpg", "IMG_1.xmp"]);
    library.keep("IMG_1.dng");
    assert_eq!(library.names(""), ["IMG_1.jpg", "IMG_1.xmp"]);
    assert_eq!(library.names(".maple/trash"), ["IMG_1.dng", "IMG_1.xmp"]);
}

#[test]
fn a_second_photo_of_the_same_name_keeps_both() {
    let library = Library::with(&["IMG_1.dng"]);
    library.keep("IMG_1.dng");
    fs::write(library.path("IMG_1.dng"), "another").unwrap();
    let second = library.keep("IMG_1.dng");
    assert_eq!(second, library.trashed("IMG_1.1.dng"));
    assert_eq!(library.listed(), ["IMG_1.dng", "IMG_1.dng"]);
}

#[test]
fn a_numbered_photo_restores_under_the_name_it_had() {
    let library = Library::with(&["Album/IMG_1.dng", "Album/IMG_1.xmp"]);
    library.keep("Album/IMG_1.dng");
    fs::write(library.path("Album/IMG_1.dng"), "another").unwrap();
    fs::write(library.path("Album/IMG_1.xmp"), "its edits").unwrap();
    let second = library.keep("Album/IMG_1.dng");
    assert_eq!(second, library.trashed("Album/IMG_1.1.dng"));
    assert_eq!(
        fs::read_to_string(library.trashed("Album/IMG_1.1.dng.origpath")).unwrap(),
        Path::new("Album").join("IMG_1.dng").to_string_lossy()
    );

    let back = restore(&second, library.root()).unwrap();
    assert_eq!(back, library.path("Album/IMG_1.dng"));
    assert_eq!(fs::read_to_string(&back).unwrap(), "another");
    assert_eq!(library.names("Album"), ["IMG_1.dng", "IMG_1.xmp"]);
    assert_eq!(
        fs::read_to_string(library.path("Album/IMG_1.xmp")).unwrap(),
        "its edits"
    );
    assert!(!library.trashed("Album/IMG_1.1.dng.origpath").exists());
}

#[test]
fn a_record_that_points_outside_the_saved_folder_is_ignored() {
    for hostile in [
        "../escaped.dng",
        "/tmp/escaped.dng",
        "C:\\escaped.dng",
        ".maple/trash/x.dng",
        "",
    ] {
        let library = Library::with(&["Album/IMG_1.dng"]);
        let kept = library.keep("Album/IMG_1.dng");
        fs::write(library.trashed("Album/IMG_1.dng.origpath"), hostile).unwrap();
        assert_eq!(library.listed(), ["Album/IMG_1.dng"], "{hostile}");
        let back = restore(&kept, library.root()).unwrap();
        assert_eq!(back, library.path("Album/IMG_1.dng"), "{hostile}");
    }
}

#[test]
fn a_record_written_on_windows_reads_here() {
    let library = Library::with(&["Album/IMG_1.dng"]);
    let kept = library.keep("Album/IMG_1.dng");
    fs::write(
        library.trashed("Album/IMG_1.dng.origpath"),
        "Other\\IMG_9.dng",
    )
    .unwrap();
    assert_eq!(library.listed(), ["Other/IMG_9.dng"]);
    assert_eq!(
        restore(&kept, library.root()).unwrap(),
        library.path("Other/IMG_9.dng")
    );
}

#[test]
fn a_photo_outside_the_saved_folder_or_already_in_the_trash_is_refused() {
    let library = Library::with(&["IMG_1.dng"]);
    let elsewhere = Library::with(&["IMG_2.dng"]);
    assert!(keep(&elsewhere.path("IMG_2.dng"), library.root()).is_err());
    let kept = library.keep("IMG_1.dng");
    assert!(keep(&kept, library.root()).is_err());
    assert!(kept.is_file());
}

#[test]
fn restore_puts_the_photo_and_its_edits_back_and_clears_the_trash() {
    let library = Library::with(&["2025/Maui/IMG_1.dng", "2025/Maui/IMG_1.xmp"]);
    let kept = library.keep("2025/Maui/IMG_1.dng");
    fs::remove_dir_all(library.path("2025")).unwrap();
    let back = restore(&kept, library.root()).unwrap();
    assert_eq!(back, library.path("2025/Maui/IMG_1.dng"));
    assert_eq!(library.names("2025/Maui"), ["IMG_1.dng", "IMG_1.xmp"]);
    assert!(library.listed().is_empty());
    assert!(fs::read_dir(folder_of(library.root()))
        .unwrap()
        .next()
        .is_none());
}

#[test]
fn restore_onto_a_taken_name_lands_as_restored_and_takes_its_edits_along() {
    let library = Library::with(&["IMG_1.dng", "IMG_1.xmp"]);
    let kept = library.keep("IMG_1.dng");
    fs::write(library.path("IMG_1.dng"), "newer").unwrap();
    let back = restore(&kept, library.root()).unwrap();
    assert_eq!(back, library.path("IMG_1.restored.dng"));
    assert_eq!(
        library.names(""),
        ["IMG_1.dng", "IMG_1.restored.dng", "IMG_1.restored.xmp"]
    );
    assert_eq!(
        fs::read_to_string(library.path("IMG_1.dng")).unwrap(),
        "newer"
    );
}

#[test]
fn restore_counts_on_when_the_restored_name_is_taken_too() {
    let names: Vec<String> = restored_names("IMG_1.dng").take(4).collect();
    assert_eq!(
        names,
        [
            "IMG_1.dng",
            "IMG_1.restored.dng",
            "IMG_1.restored.1.dng",
            "IMG_1.restored.2.dng"
        ]
    );
    assert_eq!(restored_names("notes").nth(1).unwrap(), "notes.restored");
}

#[test]
fn restore_and_delete_refuse_what_is_not_in_this_trash() {
    let library = Library::with(&["IMG_1.dng", "Album/IMG_2.dng"]);
    library.keep("Album/IMG_2.dng");
    let photo = library.path("IMG_1.dng");
    assert!(restore(&photo, library.root()).is_err());
    assert!(delete(&photo, library.root()).is_err());
    let climbing = library.trashed("Album/../../../IMG_1.dng");
    assert!(delete(&climbing, library.root()).is_err());
    assert!(photo.is_file());
}

#[test]
fn delete_removes_the_photo_its_own_edits_and_its_marker_and_nothing_else() {
    let library = Library::with(&["IMG_1.dng", "IMG_1.xmp", "IMG_2.dng", "IMG_2.xmp"]);
    let first = library.keep("IMG_1.dng");
    library.keep("IMG_2.dng");
    delete(&first, library.root()).unwrap();
    assert_eq!(library.names(".maple/trash"), ["IMG_2.dng", "IMG_2.xmp"]);
    assert_eq!(markers_of(&first), Vec::<PathBuf>::new());
    assert_eq!(library.listed(), ["IMG_2.dng"]);
}

#[test]
fn delete_leaves_a_sidecar_another_trashed_photo_reads() {
    let library = Library::with(&["IMG_1.dng", "IMG_1.jpg", "IMG_1.xmp"]);
    let raw = library.keep("IMG_1.dng");
    library.keep("IMG_1.jpg");
    delete(&raw, library.root()).unwrap();
    assert_eq!(library.names(".maple/trash"), ["IMG_1.jpg", "IMG_1.xmp"]);
}

#[test]
fn a_trashed_folder_lists_and_restores_file_by_file() {
    let library = Library::with(&[
        "Album/IMG_1.dng",
        "Album/IMG_1.xmp",
        "Album/Day 2/IMG_2.dng",
    ]);
    let kept = keep_folder(&library.path("Album"), library.root()).unwrap();
    assert_eq!(kept, library.trashed("Album"));
    assert!(!library.path("Album").exists());
    assert_eq!(
        library.listed(),
        ["Album/Day 2/IMG_2.dng", "Album/IMG_1.dng"]
    );
    assert!(list(library.root()).iter().all(|item| item.day.is_some()));
    for item in list(library.root()) {
        restore(&item.path, library.root()).unwrap();
    }
    assert_eq!(library.names("Album"), ["IMG_1.dng", "IMG_1.xmp"]);
    assert_eq!(library.names("Album/Day 2"), ["IMG_2.dng"]);
    assert!(fs::read_dir(folder_of(library.root()))
        .unwrap()
        .next()
        .is_none());
}

#[test]
fn a_second_folder_of_the_same_name_is_numbered() {
    let library = Library::with(&["Album/IMG_1.dng"]);
    keep_folder(&library.path("Album"), library.root()).unwrap();
    fs::create_dir(library.path("Album")).unwrap();
    let second = keep_folder(&library.path("Album"), library.root()).unwrap();
    assert_eq!(second, library.trashed("Album.1"));
}

#[test]
fn the_list_is_newest_first_and_hides_what_is_not_a_trashed_file() {
    let library = Library::with(&["a.dng", "b.dng", "c.dng", "d.dng"]);
    for name in ["a.dng", "b.dng", "c.dng", "d.dng"] {
        library.keep(name);
    }
    library.date("a.dng", "2026-12-01");
    library.date("b.dng", "2026-12-10");
    unmark(&library.trashed("c.dng"));
    fs::create_dir(library.trashed("d.dng.restored-2026-12-11")).unwrap();
    fs::write(library.trashed("e.dng.origpath"), "").unwrap();
    fs::write(library.trashed(".hidden.dng"), "").unwrap();
    fs::write(library.trashed("f.dng.tmp.12-00ab"), "").unwrap();
    assert_eq!(library.listed(), ["b.dng", "a.dng", "c.dng"]);
}

#[test]
fn the_sweep_deletes_only_what_is_past_thirty_whole_days() {
    let library = Library::with(&["old.dng", "old.xmp", "edge.dng", "new.dng", "undated.dng"]);
    for name in ["old.dng", "edge.dng", "new.dng", "undated.dng"] {
        library.keep(name);
    }
    library.date("old.dng", "2026-11-16");
    library.date("edge.dng", "2026-11-17");
    library.date("new.dng", "2026-12-16");
    unmark(&library.trashed("undated.dng"));
    assert_eq!(sweep(library.root(), today()), 1);
    assert_eq!(
        library.names(".maple/trash"),
        ["edge.dng", "new.dng", "undated.dng"]
    );
}

#[test]
fn the_sweep_ages_out_an_item_the_mac_already_restored_by_copy() {
    let library = Library::with(&["IMG_1.dng"]);
    let kept = library.keep("IMG_1.dng");
    unmark(&kept);
    fs::create_dir(library.trashed("IMG_1.dng.restored-2026-11-01")).unwrap();
    assert_eq!(sweep(library.root(), today()), 1);
    assert!(!folder_of(library.root()).exists() || library.names(".maple/trash").is_empty());
}

#[test]
fn the_sweep_clears_markers_and_old_sidecars_left_with_no_photo() {
    let library = Library::with(&["Album/IMG_1.dng", "Album/IMG_1.xmp", "Album/IMG_2.dng"]);
    library.keep("Album/IMG_1.dng");
    library.keep("Album/IMG_2.dng");
    fs::remove_file(library.trashed("Album/IMG_1.dng")).unwrap();
    let orphan = library.trashed("Album/IMG_1.xmp");
    assert_eq!(sweep(library.root(), today()), 2);
    assert!(!library.trashed("Album/IMG_1.dng.origpath").exists());
    assert!(orphan.is_file(), "a recent sidecar waits its thirty days");
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(40 * 86_400);
    fs::File::options()
        .write(true)
        .open(&orphan)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    assert_eq!(sweep(library.root(), Day::today()), 1);
    assert_eq!(library.names(".maple/trash/Album"), ["IMG_2.dng"]);
}
