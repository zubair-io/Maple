use crate::arrange::{arrange, natural_cmp, ArrangeFacts, GroupBy, SortKey};
use std::cmp::Ordering;

fn photo(name: &str, captured: Option<i64>, day: &str, stars: u8, camera: &str) -> ArrangeFacts {
    ArrangeFacts {
        name: name.into(),
        captured,
        day: day.into(),
        stars,
        bytes: u64::from(stars) * 10,
        changed: None,
        camera: camera.into(),
    }
}

fn library() -> Vec<ArrangeFacts> {
    vec![
        photo("IMG_10.JPG", Some(300), "2026-03-08", 4, "X-T5"),
        photo("IMG_9.JPG", Some(100), "2026-03-07", 2, "X-T5"),
        photo("DJI_1.DNG", Some(200), "2026-03-07", 5, "Mavic 3 Pro"),
        photo("scan.tif", None, "", 0, ""),
    ]
}

fn names(photos: &[ArrangeFacts], order: &[usize]) -> Vec<String> {
    order.iter().map(|&i| photos[i].name.clone()).collect()
}

#[test]
fn names_sort_by_digit_value_and_ignore_case() {
    assert_eq!(natural_cmp("IMG_9", "IMG_10"), Ordering::Less);
    assert_eq!(natural_cmp("img_010", "IMG_10"), Ordering::Equal);
    assert_eq!(natural_cmp("a", "B"), Ordering::Less);
}

#[test]
fn days_follow_capture_time_with_undated_last() {
    let photos = library();
    let up = arrange(&photos, SortKey::Captured, true, GroupBy::Day);
    assert_eq!(
        names(&photos, &up.order),
        ["IMG_9.JPG", "DJI_1.DNG", "IMG_10.JPG", "scan.tif"]
    );
    let keys: Vec<(&str, usize, usize)> = up
        .groups
        .iter()
        .map(|g| (g.key.as_str(), g.start, g.count))
        .collect();
    assert_eq!(
        keys,
        [("2026-03-07", 0, 2), ("2026-03-08", 2, 1), ("", 3, 1)]
    );
    let down = arrange(&photos, SortKey::Captured, false, GroupBy::Day);
    assert_eq!(
        names(&photos, &down.order),
        ["IMG_10.JPG", "DJI_1.DNG", "IMG_9.JPG", "scan.tif"]
    );
}

#[test]
fn other_sorts_order_inside_each_group() {
    let photos = library();
    let by_rating = arrange(&photos, SortKey::Rating, false, GroupBy::Camera);
    assert_eq!(
        names(&photos, &by_rating.order),
        ["DJI_1.DNG", "IMG_10.JPG", "IMG_9.JPG", "scan.tif"]
    );
    assert_eq!(by_rating.groups[0].key, "Mavic 3 Pro");
    let by_name = arrange(&photos, SortKey::Name, true, GroupBy::Nothing);
    assert_eq!(
        names(&photos, &by_name.order),
        ["DJI_1.DNG", "IMG_9.JPG", "IMG_10.JPG", "scan.tif"]
    );
    assert!(by_name.groups.is_empty());
}

#[test]
fn photos_missing_the_key_stay_last_either_way() {
    let photos = library();
    let down = arrange(&photos, SortKey::Captured, false, GroupBy::Nothing);
    assert_eq!(names(&photos, &down.order).last().unwrap(), "scan.tif");
    let edited: Vec<ArrangeFacts> = photos
        .iter()
        .map(|p| ArrangeFacts {
            changed: (p.name == "IMG_9.JPG").then_some(50),
            ..p.clone()
        })
        .collect();
    let changed = arrange(&edited, SortKey::Changed, false, GroupBy::Nothing);
    assert_eq!(names(&edited, &changed.order)[0], "IMG_9.JPG");
}
