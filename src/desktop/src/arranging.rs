//! What the open folder's grid shows: the photos the filter row's query keeps, in the
//! View menu's order, folded into its groups. The query grammar and the ordering are the
//! shared ones every Maple app reads (`maple_browse::query` and `maple_browse::arrange`).
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{Context, Entity, Subscription, Task};
use maple_browse::{
    arrange::{arrange, ArrangeFacts, GroupBy, SortKey},
    query::{self, Facet, Kind, PhotoFacts, Query},
};
use maple_sidecar::Flag;

use crate::{
    app::Browser,
    culling::Culling,
    info,
    library::{MediaKind, Photo},
    maple_trash::Day,
    settings::FolderView,
    text_field::TextField,
};

const BATCH: usize = 48;
const JPEG_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "JPG", "JPEG"];

/// What a photo's file says about when and with what it was taken.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Taken {
    at: Option<i64>,
    camera: String,
    paired: bool,
    /// The oriented pixel size, which gives the photo its shape in the grid.
    pub(crate) dimensions: Option<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct View {
    pub(crate) sort: SortKey,
    pub(crate) ascending: bool,
    pub(crate) group: GroupBy,
}

impl Default for View {
    fn default() -> Self {
        Self {
            sort: SortKey::Captured,
            ascending: true,
            group: GroupBy::Day,
        }
    }
}

pub(crate) const SORTS: [(SortKey, &str, &str); 5] = [
    (SortKey::Captured, "captured", "Capture time"),
    (SortKey::Name, "name", "Name"),
    (SortKey::Rating, "rating", "Rating"),
    (SortKey::Size, "size", "Size"),
    (SortKey::Changed, "changed", "Changed"),
];
pub(crate) const GROUPS: [(GroupBy, &str, &str); 3] = [
    (GroupBy::Day, "day", "Day"),
    (GroupBy::Camera, "camera", "Camera"),
    (GroupBy::Nothing, "nothing", "Nothing"),
];

impl View {
    pub(crate) fn saved(saved: &FolderView) -> Self {
        let unset = Self::default();
        Self {
            sort: SortKey::from_key(&saved.sort).unwrap_or(unset.sort),
            ascending: saved.ascending,
            group: GroupBy::from_key(&saved.group).unwrap_or(unset.group),
        }
    }

    pub(crate) fn to_save(self, list: bool) -> FolderView {
        let key_of = |keys: &[(&str, bool)]| {
            keys.iter()
                .find(|(_, chosen)| *chosen)
                .map(|(key, _)| (*key).to_owned())
                .unwrap_or_default()
        };
        FolderView {
            sort: key_of(&SORTS.map(|(sort, key, _)| (key, sort == self.sort))),
            ascending: self.ascending,
            group: key_of(&GROUPS.map(|(group, key, _)| (key, group == self.group))),
            list,
        }
    }
}

/// One folding group of the grid, and where its photos sit among those shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Section {
    pub(crate) key: String,
    pub(crate) title: String,
    pub(crate) count: usize,
    pub(crate) picks: usize,
    pub(crate) folded: bool,
    pub(crate) start: usize,
    pub(crate) shown: usize,
}

impl Section {
    /// "7 photos · 2 picks".
    pub(crate) fn holding(&self) -> String {
        let counted = |count: usize, noun: &str| {
            let plural = if count == 1 { "" } else { "s" };
            format!("{count} {noun}{plural}")
        };
        std::iter::once(counted(self.count, "photo"))
            .chain((self.picks > 0).then(|| counted(self.picks, "pick")))
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Arranged {
    /// The photos the grid draws, in order: every match outside a folded group.
    pub(crate) shown: Vec<usize>,
    pub(crate) matched: Vec<usize>,
    pub(crate) sections: Vec<Section>,
}

#[derive(Default)]
pub(crate) struct Arranging {
    /// The filter row's whole state, as the query grammar spells it.
    pub(crate) input: String,
    pub(crate) query: Query,
    pub(crate) field: Option<Entity<TextField>>,
    pub(crate) watching: Vec<Subscription>,
    pub(crate) facet_menu: Option<Facet>,
    pub(crate) view: View,
    folded: HashSet<String>,
    pub(crate) sections: Vec<Section>,
    pub(crate) matched: Arc<[usize]>,
    /// The days the matched photos were taken on, once every one's capture time is known.
    pub(crate) dates: Option<String>,
    facts: Vec<PhotoFacts>,
    taken: HashMap<PathBuf, Taken>,
    reading: Option<Task<()>>,
    /// How many photos the folders inside the open one hold, once counted.
    pub(crate) inside: Option<usize>,
    counting: Option<Task<()>>,
    pub(crate) scope: crate::scope::Scope,
    pub(crate) scope_open: bool,
    pub(crate) scoping: Option<Task<()>>,
    pub(crate) wider: crate::scope::Wider,
}

impl Arranging {
    pub(crate) fn filtering(&self) -> bool {
        !self.query.text.is_empty() || !self.query.facets.is_empty()
    }

    /// Which RAWs have a JPEG beside them was read under the old stacking choice.
    pub(crate) fn forget_pairs(&mut self) {
        self.taken.clear();
    }

    pub(crate) fn reading(&self) -> bool {
        self.reading.is_some()
    }

    /// A facet's menu rows: `any`, then each value, with how many photos each would show.
    pub(crate) fn counts(&self, facet: Facet) -> Vec<(String, usize)> {
        query::facet_counts(&self.query, &query::prepare(&self.facts), facet)
    }

    /// The camera as the photos spell it, for a chip whose query value is lower case.
    pub(crate) fn written(&self, facet: Facet) -> Option<&str> {
        self.query
            .written
            .iter()
            .find(|(written, _)| *written == facet)
            .map(|(_, value)| value.as_str())
    }
}

fn kind(photo: &Photo, paired: bool) -> Kind {
    let extension = photo
        .path
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match (photo.kind, extension.as_str()) {
        (MediaKind::Raw, _) if paired => Kind::Pair,
        (MediaKind::Raw, _) => Kind::Raw,
        (MediaKind::Raster, "jpg" | "jpeg") => Kind::Jpeg,
        (MediaKind::Raster, "heic" | "heif") => Kind::Heic,
        (MediaKind::Raster, _) => Kind::Other,
    }
}

fn seconds_changed(photo: &Photo) -> i64 {
    i64::try_from(photo.modified_ns / 1_000_000_000).unwrap_or(i64::MAX)
}

/// What the query matches each photo against. `written` holds the sidecars saved since
/// the folder was listed, which `Photo::sidecar` doesn't know about yet.
pub(crate) fn photo_facts(
    photos: &[Photo],
    culling: &[Culling],
    written: &HashSet<PathBuf>,
    taken: &HashMap<PathBuf, Taken>,
) -> Vec<PhotoFacts> {
    let unread = Taken::default();
    let unmarked = Culling::default();
    photos
        .iter()
        .enumerate()
        .map(|(index, photo)| {
            let marks = culling.get(index).unwrap_or(&unmarked);
            let read = taken.get(&photo.path).unwrap_or(&unread);
            let has_sidecar = photo.sidecar.is_some()
                || photo
                    .sidecar_target()
                    .is_some_and(|sidecar| written.contains(&sidecar));
            PhotoFacts {
                name: photo.name.clone(),
                stars: marks.rating,
                flag: match marks.flag {
                    Flag::Pick => query::Flag::Pick,
                    Flag::Reject => query::Flag::Reject,
                    Flag::Unflagged => query::Flag::None,
                },
                label: marks.label.map(|label| label.word().to_owned()),
                kind: kind(photo, read.paired),
                edited: has_sidecar || marks.edited,
                camera: read.camera.clone(),
                folder: photo
                    .path
                    .parent()
                    .map(crate::folder_menu::name_of)
                    .unwrap_or_default(),
            }
        })
        .collect()
}

/// A photo with no capture time takes the file's own, so every photo has a day.
fn order_facts(photo: &Photo, facts: &PhotoFacts, taken: Option<&Taken>) -> ArrangeFacts {
    let changed = seconds_changed(photo);
    let captured = taken.and_then(|taken| taken.at).unwrap_or(changed);
    ArrangeFacts {
        name: facts.name.clone(),
        captured: Some(captured),
        day: Day::of_seconds(captured).to_string(),
        stars: facts.stars,
        bytes: photo.size,
        changed: Some(changed),
        camera: facts.camera.clone(),
    }
}

fn dates(taken: impl Iterator<Item = Option<i64>>) -> Option<String> {
    let days: Vec<i64> = taken.collect::<Option<_>>()?;
    let (first, last) = (days.iter().min()?, days.iter().max()?);
    Some(Day::of_seconds(*first).span(Day::of_seconds(*last)))
}

fn title(group: GroupBy, key: &str) -> String {
    match group {
        GroupBy::Day => Day::parse(key).map_or_else(|| "No date".to_owned(), Day::long),
        GroupBy::Camera if key.is_empty() => "Unknown camera".to_owned(),
        GroupBy::Camera | GroupBy::Nothing => key.to_owned(),
    }
}

pub(crate) fn arranged(
    facts: &[PhotoFacts],
    ordering: &[ArrangeFacts],
    query: &Query,
    view: View,
    folded: &HashSet<String>,
) -> Arranged {
    let prepared = query::prepare(facts);
    let kept: Vec<usize> = prepared
        .iter()
        .enumerate()
        .filter(|(_, photo)| query::matches(query, photo, None))
        .map(|(index, _)| index)
        .collect();
    let kept_ordering: Vec<ArrangeFacts> =
        kept.iter().map(|&index| ordering[index].clone()).collect();
    let arrangement = arrange(&kept_ordering, view.sort, view.ascending, view.group);
    let matched: Vec<usize> = arrangement.order.iter().map(|&at| kept[at]).collect();
    if arrangement.groups.is_empty() {
        return Arranged {
            shown: matched.clone(),
            matched,
            sections: Vec::new(),
        };
    }
    let (shown, sections) = arrangement.groups.into_iter().fold(
        (Vec::new(), Vec::new()),
        |(mut shown, mut sections), group| {
            let members = &matched[group.start..group.start + group.count];
            let is_folded = folded.contains(&group.key);
            sections.push(Section {
                title: title(view.group, &group.key),
                count: group.count,
                picks: members
                    .iter()
                    .filter(|&&index| facts[index].flag == query::Flag::Pick)
                    .count(),
                folded: is_folded,
                start: shown.len(),
                shown: if is_folded { 0 } else { group.count },
                key: group.key,
            });
            if !is_folded {
                shown.extend_from_slice(members);
            }
            (shown, sections)
        },
    );
    Arranged {
        shown,
        matched,
        sections,
    }
}

/// An EXIF "YYYY:MM:DD HH:MM:SS" as seconds, read as if it were UTC: the camera's clock
/// carries no zone, and only the order and the day matter here.
pub(crate) fn seconds(exif: &str) -> Option<i64> {
    let mut parts = exif
        .trim()
        .split([':', ' ', '-', 'T'])
        .map(|part| part.parse::<i64>().ok());
    let mut next = || parts.next().flatten();
    let (year, month, day) = (next()?, next()?, next()?);
    let (hour, minute, second) = (next()?, next()?, next().unwrap_or(0));
    let midnight = Day::parse(&format!("{year:04}-{month:02}-{day:02}"))?;
    Some(Day::of_seconds(0).days_until(midnight) * 86_400 + hour * 3_600 + minute * 60 + second)
}

pub(crate) fn read(photo: &Photo, pairs_as_one: bool) -> Taken {
    let (captured, camera, dimensions) = info::taken(photo);
    let paired = pairs_as_one
        && photo.kind == MediaKind::Raw
        && JPEG_EXTENSIONS
            .iter()
            .any(|extension| photo.path.with_extension(extension).is_file());
    Taken {
        at: captured.as_deref().and_then(seconds),
        camera,
        paired,
        dimensions,
    }
}

impl Browser {
    /// Recomputes which photos the grid shows and how they are grouped, after the photos,
    /// their culling, the query or the view changed.
    /// Until the sidecars are read, a query about them cannot say what it shows; until
    /// the files are read, the grid stays in name order so it takes its order once.
    pub(crate) fn refilter(&mut self) {
        let arranging = &self.grid_menu.arranging;
        let facts = photo_facts(
            &self.photos,
            &self.culling,
            &self.written_sidecars,
            &arranging.taken,
        );
        let found = if self.waits_for_sidecars() {
            Arranged::default()
        } else {
            let ordering: Vec<ArrangeFacts> = self
                .photos
                .iter()
                .zip(&facts)
                .map(|(photo, facts)| order_facts(photo, facts, arranging.taken.get(&photo.path)))
                .collect();
            let view = if arranging.reading() {
                View {
                    sort: SortKey::Name,
                    ascending: true,
                    group: GroupBy::Nothing,
                }
            } else {
                arranging.view
            };
            arranged(&facts, &ordering, &arranging.query, view, &arranging.folded)
        };
        self.shown = found.shown.into();
        self.aspects = self
            .shown
            .iter()
            .map(|&index| {
                let taken = self.grid_menu.arranging.taken.get(&self.photos[index].path);
                crate::grid_lines::aspect(taken.and_then(|taken| taken.dimensions))
            })
            .collect();
        let arranging = &mut self.grid_menu.arranging;
        arranging.dates = dates(found.matched.iter().map(|&index| {
            let taken = arranging.taken.get(&self.photos[index].path);
            taken.and_then(|taken| taken.at)
        }));
        arranging.facts = facts;
        arranging.matched = found.matched.into();
        arranging.sections = found.sections;
        let shown = self.shown.clone();
        self.selection.keep_only(&shown);
    }

    pub(crate) fn waits_for_sidecars(&self) -> bool {
        let arranging = &self.grid_menu.arranging;
        let reads_sidecars = arranging.view.sort == SortKey::Rating
            || arranging.query.facets.iter().any(|(facet, _)| {
                matches!(
                    facet,
                    Facet::Rating | Facet::Flag | Facet::Label | Facet::Edited
                )
            });
        !self.culling_ready && reads_sidecars
    }

    pub(crate) fn set_view(&mut self, change: impl FnOnce(&mut View), cx: &mut Context<Self>) {
        change(&mut self.grid_menu.arranging.view);
        self.save_view();
        self.regrid();
        cx.notify();
    }

    /// Choosing the sort the folder already has turns it the other way round.
    pub(crate) fn choose_sort(&mut self, sort: SortKey, cx: &mut Context<Self>) {
        self.set_view(
            |view| {
                view.ascending = view.sort != sort || !view.ascending;
                view.sort = sort;
            },
            cx,
        );
    }

    /// The View menu's choices are kept for the folder they were made in.
    pub(crate) fn save_view(&self) {
        let Some(folder) = self.folder.as_deref() else {
            return;
        };
        let key = folder.to_string_lossy().into_owned();
        let view = self.grid_menu.arranging.view.to_save(self.grid_menu.list);
        self.save_setting(|settings| {
            settings.folder_views.insert(key, view);
        });
    }

    pub(crate) fn toggle_fold(&mut self, key: &str, cx: &mut Context<Self>) {
        let folded = &mut self.grid_menu.arranging.folded;
        if !folded.remove(key) {
            folded.insert(key.to_owned());
        }
        self.refilter();
        cx.notify();
    }

    pub(crate) fn set_query(&mut self, input: String, cx: &mut Context<Self>) {
        let arranging = &mut self.grid_menu.arranging;
        arranging.query = query::parse(&input);
        arranging.input = input;
        self.regrid();
        self.count_wider(cx);
        cx.notify();
    }

    /// A newly opened folder starts unfiltered, in the view kept for it; the same folder
    /// listed again keeps its query, and what was read for files that are still there.
    pub(crate) fn arranging_follows(&mut self, folder: &Path, cx: &mut Context<Self>) {
        let listed: HashSet<&PathBuf> = self.photos.iter().map(|photo| &photo.path).collect();
        if self.folder.as_deref() != Some(folder) {
            let saved = self.settings.as_ref().and_then(|settings| {
                settings
                    .load()
                    .folder_views
                    .get(folder.to_string_lossy().as_ref())
                    .cloned()
            });
            self.grid_menu.list = saved.as_ref().is_some_and(|saved| saved.list);
            self.grid_menu.arranging = Arranging {
                view: saved.as_ref().map(View::saved).unwrap_or_default(),
                ..Arranging::default()
            };
        }
        let arranging = &mut self.grid_menu.arranging;
        arranging.taken.retain(|path, _| listed.contains(path));
        arranging.reading = None;
        self.read_taken(cx);
        if self.photos.is_empty() && !self.subfolders.is_empty() {
            self.count_inside(folder, cx);
        } else {
            self.grid_menu.arranging.inside = None;
        }
    }

    /// Counts the photos in the folders inside `folder` off the UI thread, for the title
    /// of a folder that holds folders.
    pub(crate) fn count_inside(&mut self, folder: &Path, cx: &mut Context<Self>) {
        let (folder, pairs_as_one) = (folder.to_path_buf(), self.stack_pairs);
        let counted = cx.background_executor().spawn(async move {
            crate::folders::descendants(&folder)
                .iter()
                .filter_map(|inside| crate::library::listing(inside, pairs_as_one).ok())
                .map(|photos| photos.len())
                .sum::<usize>()
        });
        self.grid_menu.arranging.counting = Some(cx.spawn(async move |this, cx| {
            let inside = counted.await;
            let _ = this.update(cx, |this, cx| {
                this.grid_menu.arranging.inside = Some(inside);
                cx.notify();
            });
        }));
    }

    /// Reads the capture times and cameras off the UI thread; the grid takes its order
    /// once when all are in, so it does not shuffle while they arrive.
    fn read_taken(&mut self, cx: &mut Context<Self>) {
        let arranging = &self.grid_menu.arranging;
        let unread: Arc<[Photo]> = self
            .photos
            .iter()
            .filter(|photo| !arranging.taken.contains_key(&photo.path))
            .cloned()
            .collect();
        if unread.is_empty() {
            return;
        }
        let pairs_as_one = self.stack_pairs;
        self.grid_menu.arranging.reading = Some(cx.spawn(async move |this, cx| {
            for start in (0..unread.len()).step_by(BATCH) {
                let batch = unread.clone();
                let found = cx
                    .background_executor()
                    .spawn(async move {
                        batch[start..(start + BATCH).min(batch.len())]
                            .iter()
                            .map(|photo| (photo.path.clone(), read(photo, pairs_as_one)))
                            .collect::<Vec<_>>()
                    })
                    .await;
                let alive = this.update(cx, |this, _| this.grid_menu.arranging.taken.extend(found));
                if alive.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.grid_menu.arranging.reading = None;
                this.refilter();
                if let Some(cursor) = this.selection.cursor() {
                    this.scroll_to_photo(cursor);
                }
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests;
