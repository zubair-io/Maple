//! The grid's order, as the Windows app's Browse sort: by name, by when the photo was
//! taken, or by rating. A photo with no capture time takes the file's modified time, and
//! ties fall back to the name, so the order never depends on the listing.
use std::{cmp::Reverse, collections::HashMap, path::PathBuf, sync::Arc};

use gpui::{Context, Task};

use crate::{app::Browser, culling::Culling, info, library::Photo};

const BATCH: usize = 48;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sort {
    #[default]
    Name,
    Newest,
    Oldest,
    Rating,
}

impl Sort {
    pub(crate) const ALL: [Self; 4] = [Self::Name, Self::Newest, Self::Oldest, Self::Rating];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Newest => "Newest",
            Self::Oldest => "Oldest",
            Self::Rating => "Rating",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sort| sort.label() == key)
    }

    fn by_date(self) -> bool {
        matches!(self, Self::Newest | Self::Oldest)
    }
}

#[derive(Default)]
pub(crate) struct Sorting {
    pub(crate) order: Sort,
    /// When each photo was taken, in seconds; `None` once read and found missing.
    taken: HashMap<PathBuf, Option<i64>>,
    reading: Option<Task<()>>,
}

impl Sorting {
    pub(crate) fn saved(key: Option<&str>) -> Self {
        Self {
            order: key.and_then(Sort::from_key).unwrap_or_default(),
            ..Self::default()
        }
    }
}

/// Days from 1970-01-01 to a civil date, by Howard Hinnant's algorithm.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// An EXIF "YYYY:MM:DD HH:MM:SS" as seconds, read as if it were UTC: the camera's clock
/// carries no zone, and only the order matters here.
fn seconds(exif: &str) -> Option<i64> {
    let mut parts = exif
        .trim()
        .split([':', ' ', '-', 'T'])
        .map(|part| part.parse::<i64>().ok());
    let mut next = || parts.next().flatten();
    let (year, month, day) = (next()?, next()?, next()?);
    let (hour, minute, second) = (next()?, next()?, next().unwrap_or(0));
    let valid = (1..=12).contains(&month) && (1..=31).contains(&day) && year > 0;
    valid.then(|| days(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// `shown` in the chosen order. By name it is left as the listing has it.
pub(crate) fn ordered(
    mut shown: Vec<usize>,
    photos: &[Photo],
    culling: &[Culling],
    sorting: &Sorting,
) -> Vec<usize> {
    let when = |index: &usize| {
        let photo = &photos[*index];
        let taken = sorting.taken.get(&photo.path).copied().flatten();
        taken.unwrap_or((photo.modified_ns / 1_000_000_000) as i64)
    };
    match sorting.order {
        Sort::Name => {}
        Sort::Newest => shown.sort_by_key(|index| (Reverse(when(index)), *index)),
        Sort::Oldest => shown.sort_by_key(|index| (when(index), *index)),
        Sort::Rating => shown.sort_by_key(|index| {
            let rating = culling.get(*index).map_or(0, |culling| culling.rating);
            (Reverse(rating), *index)
        }),
    }
    shown
}

impl Browser {
    pub(crate) fn set_sort(&mut self, order: Sort, cx: &mut Context<Self>) {
        self.grid_menu.sort.order = order;
        self.save_setting(|settings| settings.grid_sort = Some(order.label().to_owned()));
        self.regrid();
        self.read_capture_times(cx);
        cx.notify();
    }

    /// A folder listed again keeps what was read for the files that are still there.
    pub(crate) fn sort_follows(&mut self, cx: &mut Context<Self>) {
        let listed: std::collections::HashSet<&PathBuf> =
            self.photos.iter().map(|photo| &photo.path).collect();
        let sorting = &mut self.grid_menu.sort;
        sorting.taken.retain(|path, _| listed.contains(path));
        sorting.reading = None;
        self.read_capture_times(cx);
    }

    /// Reads the capture times off the UI thread; the grid takes its order once when all
    /// are in, so it does not shuffle while they arrive.
    fn read_capture_times(&mut self, cx: &mut Context<Self>) {
        let sorting = &self.grid_menu.sort;
        if !sorting.order.by_date() || sorting.reading.is_some() {
            return;
        }
        let unread: Arc<[PathBuf]> = self
            .photos
            .iter()
            .filter(|photo| !sorting.taken.contains_key(&photo.path))
            .map(|photo| photo.path.clone())
            .collect();
        if unread.is_empty() {
            return;
        }
        self.grid_menu.sort.reading = Some(cx.spawn(async move |this, cx| {
            for start in (0..unread.len()).step_by(BATCH) {
                let batch = unread.clone();
                let read = cx
                    .background_executor()
                    .spawn(async move {
                        batch[start..(start + BATCH).min(batch.len())]
                            .iter()
                            .map(|path| {
                                let taken = info::captured_at(path);
                                (path.clone(), taken.as_deref().and_then(seconds))
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;
                let alive = this.update(cx, |this, _| this.grid_menu.sort.taken.extend(read));
                if alive.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.grid_menu.sort.reading = None;
                this.refilter();
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::MediaKind;

    fn photo(name: &str, modified: u128) -> Photo {
        Photo {
            path: PathBuf::from(name),
            name: name.into(),
            kind: MediaKind::Raster,
            modified_ns: modified * 1_000_000_000,
            size: 0,
            sidecar: None,
        }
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
    fn each_order_is_stable_and_falls_back_to_the_file_time() {
        let photos = [
            photo("a", 300),
            photo("b", 100),
            photo("c", 200),
            photo("d", 100),
        ];
        let stars = |rating| Culling {
            rating,
            ..Culling::default()
        };
        let culling = [stars(0), stars(5), stars(3), stars(5)];
        let run = |order, taken: &[(&str, Option<i64>)]| {
            let sorting = Sorting {
                order,
                taken: taken
                    .iter()
                    .map(|(name, at)| (PathBuf::from(name), *at))
                    .collect(),
                reading: None,
            };
            ordered(vec![0, 1, 2, 3], &photos, &culling, &sorting)
        };
        assert_eq!(run(Sort::Name, &[]), [0, 1, 2, 3]);
        assert_eq!(run(Sort::Newest, &[]), [0, 2, 1, 3]);
        assert_eq!(run(Sort::Oldest, &[]), [1, 3, 2, 0]);
        assert_eq!(
            run(Sort::Oldest, &[("a", Some(50)), ("b", None)]),
            [0, 1, 3, 2]
        );
        assert_eq!(run(Sort::Rating, &[]), [1, 3, 2, 0]);
        assert_eq!(Sort::from_key("Oldest"), Some(Sort::Oldest));
        assert_eq!(Sorting::saved(Some("gone")).order, Sort::Name);
    }
}
