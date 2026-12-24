use super::*;

fn photo(name: &str, modified: u128, size: u64) -> Photo {
    Photo {
        path: PathBuf::from("Trip").join(name),
        name: name.into(),
        kind: if name.ends_with(".dng") {
            MediaKind::Raw
        } else {
            MediaKind::Raster
        },
        modified_ns: modified * 1_000_000_000,
        size,
        sidecar: None,
    }
}

const DAY: u128 = 86_400;

struct Folder {
    photos: Vec<Photo>,
    culling: Vec<Culling>,
    taken: HashMap<PathBuf, Taken>,
}

fn folder() -> Folder {
    let photos = vec![
        photo("a.dng", 3 * DAY, 30),
        photo("b.jpg", DAY, 10),
        photo("c.dng", DAY + 60, 20),
        photo("d.png", 2 * DAY, 40),
    ];
    let marks = |rating, flag| Culling {
        rating,
        flag,
        ..Culling::default()
    };
    let culling = vec![
        marks(0, Flag::Unflagged),
        marks(5, Flag::Pick),
        marks(3, Flag::Pick),
        marks(0, Flag::Reject),
    ];
    let taken = [
        ("a.dng", None, "X-T5", true),
        ("b.jpg", Some(5 * DAY as i64), "Z 8", false),
        ("c.dng", None, "X-T5", false),
    ]
    .into_iter()
    .map(|(name, at, camera, paired)| {
        let taken = Taken {
            at,
            camera: camera.to_owned(),
            paired,
            dimensions: None,
        };
        (PathBuf::from("Trip").join(name), taken)
    })
    .collect();
    Folder {
        photos,
        culling,
        taken,
    }
}

fn run(folder: &Folder, input: &str, view: View, folded: &[&str]) -> Arranged {
    let facts = photo_facts(
        &folder.photos,
        &folder.culling,
        &HashSet::new(),
        &folder.taken,
    );
    let ordering: Vec<ArrangeFacts> = folder
        .photos
        .iter()
        .zip(&facts)
        .map(|(photo, facts)| order_facts(photo, facts, folder.taken.get(&photo.path)))
        .collect();
    let folded = folded.iter().map(|key| (*key).to_owned()).collect();
    arranged(&facts, &ordering, &query::parse(input), view, &folded)
}

#[test]
fn days_head_the_photos_taken_on_them_oldest_first() {
    let found = run(&folder(), "", View::default(), &[]);
    assert_eq!(found.shown, [2, 3, 0, 1]);
    let headed: Vec<_> = found
        .sections
        .iter()
        .map(|section| {
            (
                section.title.as_str(),
                section.holding(),
                section.start,
                section.shown,
            )
        })
        .collect();
    assert_eq!(
        headed,
        [
            ("Friday 2 January", "1 photo \u{b7} 1 pick".to_owned(), 0, 1),
            ("Saturday 3 January", "1 photo".to_owned(), 1, 1),
            ("Sunday 4 January", "1 photo".to_owned(), 2, 1),
            (
                "Tuesday 6 January",
                "1 photo \u{b7} 1 pick".to_owned(),
                3,
                1
            ),
        ]
    );
}

#[test]
fn a_folded_group_keeps_its_header_and_hides_its_photos() {
    let found = run(&folder(), "", View::default(), &["1970-01-03"]);
    assert_eq!(found.shown, [2, 0, 1]);
    assert_eq!(found.matched, [2, 3, 0, 1]);
    let folded = &found.sections[1];
    assert_eq!((folded.folded, folded.count, folded.shown), (true, 1, 0));
    assert_eq!(found.sections[2].start, 1);
}

#[test]
fn the_query_reads_marks_kinds_and_cameras() {
    let ungrouped = View {
        sort: SortKey::Name,
        ascending: true,
        group: GroupBy::Nothing,
    };
    let shown = |input| run(&folder(), input, ungrouped, &[]).shown;
    assert_eq!(shown("flag:pick"), [1, 2]);
    assert_eq!(shown("rating:4"), [1]);
    assert_eq!(shown("kind:raw"), [0, 2]);
    assert_eq!(shown("kind:pair"), [0]);
    assert_eq!(shown("kind:jpeg"), [1]);
    assert_eq!(shown("camera:\"z 8\""), [1]);
    assert_eq!(shown("x-t5 c"), [2]);
    assert_eq!(shown("trip"), [0, 1, 2, 3]);
    assert!(run(&folder(), "", ungrouped, &[]).sections.is_empty());
}

#[test]
fn cameras_group_with_the_unknown_one_last() {
    let view = View {
        sort: SortKey::Size,
        ascending: false,
        group: GroupBy::Camera,
    };
    let found = run(&folder(), "", view, &[]);
    assert_eq!(found.shown, [0, 2, 1, 3]);
    let titles: Vec<_> = found
        .sections
        .iter()
        .map(|section| section.title.as_str())
        .collect();
    assert_eq!(titles, ["X-T5", "Z 8", "Unknown camera"]);
}

#[test]
fn an_exif_time_reads_as_seconds_and_a_broken_one_does_not() {
    assert_eq!(seconds("1970:01:02 00:00:01"), Some(86_401));
    assert_eq!(seconds("2024:02:29 12:00:00"), Some(1_709_208_000));
    assert_eq!(seconds("2024-03-01T00:00"), Some(1_709_251_200));
    assert_eq!(seconds("0000:00:00 00:00:00"), None);
    assert_eq!(seconds("soon"), None);
}

#[test]
fn a_view_is_saved_by_the_keys_the_shared_code_reads() {
    let view = View {
        sort: SortKey::Rating,
        ascending: false,
        group: GroupBy::Camera,
    };
    let saved = view.to_save(true);
    assert_eq!(
        (saved.sort.as_str(), saved.group.as_str(), saved.list),
        ("rating", "camera", true)
    );
    assert_eq!(View::saved(&saved), view);
    assert_eq!(View::saved(&FolderView::default()), View::default());
    let unknown = FolderView {
        sort: "gone".to_owned(),
        ..FolderView::default()
    };
    assert_eq!(View::saved(&unknown), View::default());
}

#[test]
fn the_dates_wait_until_every_photo_s_capture_time_is_known() {
    let at = |exif| seconds(exif);
    let (late, early) = (at("2026:03:08 23:50:00"), at("2026:03:07 00:10:00"));
    assert_eq!(
        dates([late, early].into_iter()).as_deref(),
        Some("7\u{2013}8 Mar")
    );
    assert_eq!(dates([late, None].into_iter()), None);
    assert_eq!(dates(std::iter::empty()), None);
}
