//! A folder's photos in the order a grid shows them, and the groups the
//! grid folds them into: by day, by camera, or none. One sort key orders
//! the photos inside each group; capture-time sorting also orders the days.

use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Captured,
    Name,
    Rating,
    Size,
    Changed,
}

impl SortKey {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "captured" => Some(Self::Captured),
            "name" => Some(Self::Name),
            "rating" => Some(Self::Rating),
            "size" => Some(Self::Size),
            "changed" => Some(Self::Changed),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupBy {
    Day,
    Camera,
    Nothing,
}

impl GroupBy {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "day" => Some(Self::Day),
            "camera" => Some(Self::Camera),
            "nothing" => Some(Self::Nothing),
            _ => None,
        }
    }
}

/// What ordering and grouping know about one photo. `day` is the capture
/// day as the shell reads it (`2026-03-07`), empty when unknown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArrangeFacts {
    pub name: String,
    pub captured: Option<i64>,
    pub day: String,
    pub stars: u8,
    pub bytes: u64,
    pub changed: Option<i64>,
    pub camera: String,
}

/// One folding group: its key (a day or a camera; empty for photos with
/// neither), where its photos start in the order, and how many it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub key: String,
    pub start: usize,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrangement {
    /// Indexes into the photos, in the order shown.
    pub order: Vec<usize>,
    /// Empty when grouping by nothing.
    pub groups: Vec<Group>,
}

/// Names compared as people read them: case folded, digit runs by value,
/// so `IMG_9` comes before `IMG_10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    std::iter::from_fn(|| it.next_if(char::is_ascii_digit)).collect::<String>()
                };
                let (dx, dy) = (take(&mut left), take(&mut right));
                let (tx, ty) = (dx.trim_start_matches('0'), dy.trim_start_matches('0'));
                let by_value = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
                if by_value != Ordering::Equal {
                    return by_value;
                }
            }
            (Some(x), Some(y)) => {
                let folded = x.to_lowercase().cmp(y.to_lowercase());
                if folded != Ordering::Equal {
                    return folded;
                }
                left.next();
                right.next();
            }
        }
    }
}

/// Compares by the sort key in the chosen direction; a photo missing the
/// key (no capture date, never edited) stays last either way.
fn by_key(sort: SortKey, ascending: bool, a: &ArrangeFacts, b: &ArrangeFacts) -> Ordering {
    let directed = |o: Ordering| if ascending { o } else { o.reverse() };
    let missing_last = |x: Option<i64>, y: Option<i64>| match (x, y) {
        (Some(x), Some(y)) => directed(x.cmp(&y)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    };
    match sort {
        SortKey::Captured => missing_last(a.captured, b.captured),
        SortKey::Name => Ordering::Equal,
        SortKey::Rating => directed(a.stars.cmp(&b.stars)),
        SortKey::Size => directed(a.bytes.cmp(&b.bytes)),
        SortKey::Changed => missing_last(a.changed, b.changed),
    }
}

fn group_key(group: GroupBy, photo: &ArrangeFacts) -> &str {
    match group {
        GroupBy::Day => &photo.day,
        GroupBy::Camera => &photo.camera,
        GroupBy::Nothing => "",
    }
}

/// Orders the photos and folds them into groups. Photos with no day or no
/// camera form one last group with an empty key. Ties fall back to the
/// name, then to the listing's own order, so the result never shuffles.
pub fn arrange(
    photos: &[ArrangeFacts],
    sort: SortKey,
    ascending: bool,
    group: GroupBy,
) -> Arrangement {
    let directed = |o: Ordering| if ascending { o } else { o.reverse() };
    let group_order = |a: &str, b: &str| {
        let keyed = (a.is_empty(), b.is_empty());
        match keyed {
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            _ if group == GroupBy::Day && sort == SortKey::Captured => directed(a.cmp(b)),
            _ => natural_cmp(a, b),
        }
    };
    let order: Vec<usize> = {
        let mut indexes: Vec<usize> = (0..photos.len()).collect();
        indexes.sort_by(|&i, &j| {
            let (a, b) = (&photos[i], &photos[j]);
            group_order(group_key(group, a), group_key(group, b))
                .then_with(|| by_key(sort, ascending, a, b))
                .then_with(|| directed(natural_cmp(&a.name, &b.name)))
                .then_with(|| i.cmp(&j))
        });
        indexes
    };
    let groups = if group == GroupBy::Nothing {
        Vec::new()
    } else {
        order
            .iter()
            .enumerate()
            .fold(Vec::<Group>::new(), |mut groups, (at, &index)| {
                let key = group_key(group, &photos[index]);
                match groups.last_mut() {
                    Some(last) if last.key == key => last.count += 1,
                    _ => groups.push(Group {
                        key: key.to_string(),
                        start: at,
                        count: 1,
                    }),
                }
                groups
            })
    };
    Arrangement { order, groups }
}
