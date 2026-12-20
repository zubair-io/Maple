//! Inspect: the Transit design's panel beside the grid. With it open a click selects
//! photos instead of opening them, and the panel shows what is selected: one photo's
//! facts, or the totals of several, with the rating and flag controls for all of them.
use std::{collections::BTreeSet, path::PathBuf};

use gpui::{Context, Task, Window};
use maple_sidecar::Flag;

use crate::{
    app::{Browser, Mode},
    culling::Culling,
    info,
    library::{MediaKind, Photo},
    title_row::size as file_size,
};

mod view;

pub(crate) const WIDTH: f32 = 320.0;
const MISSING: &str = "\u{2014}";

/// What the files' headers say, read off the UI thread for the selection it names.
pub(crate) struct Read {
    photos: Vec<PathBuf>,
    rows: Vec<Vec<(&'static str, String)>>,
}

#[derive(Default)]
pub(crate) struct Inspect {
    pub(crate) open: bool,
    /// The selection the read was started for.
    wanted: Vec<PathBuf>,
    read: Option<Read>,
    reading: Option<Task<()>>,
}

fn row<'a>(rows: &'a [(&'static str, String)], label: &str) -> Option<&'a str> {
    rows.iter()
        .find(|(name, value)| *name == label && value != MISSING)
        .map(|(_, value)| value.as_str())
}

fn kind(photo: &Photo) -> String {
    match photo.kind {
        MediaKind::Raw => "RAW".to_owned(),
        MediaKind::Raster => crate::library::format_of(photo),
    }
}

/// "ISO 200  f/8.0  1/500 s", from whichever of the three the file records.
fn exposure(rows: &[(&'static str, String)]) -> Option<String> {
    let parts: Vec<String> = [
        row(rows, "ISO").map(|iso| format!("ISO {iso}")),
        row(rows, "Aperture").map(str::to_owned),
        row(rows, "Shutter").map(str::to_owned),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join("  "))
}

/// One photo's facts, in the design's order.
pub(crate) fn facts_of_one(
    photo: &Photo,
    culling: &Culling,
    rows: &[(&'static str, String)],
) -> Vec<(&'static str, String)> {
    let or_missing = |value: Option<String>| value.unwrap_or_else(|| MISSING.to_owned());
    let named = |label| or_missing(row(rows, label).map(str::to_owned));
    let label = culling.label.map(|label| {
        let word = label.word();
        format!("{}{}", word[..1].to_uppercase(), &word[1..])
    });
    vec![
        ("Kind", kind(photo)),
        ("Files", photo.name.clone()),
        ("Camera", named("Body")),
        ("Lens", named("Lens")),
        ("Exposure", or_missing(exposure(rows))),
        ("Focal", named("Focal")),
        ("Taken", named("Taken")),
        ("Size", file_size(photo.size)),
        ("Label", or_missing(label)),
        (
            "Edits",
            if culling.edited { "Edited" } else { "None yet" }.to_owned(),
        ),
        ("Folder", named("Folder")),
    ]
}

/// The totals of several photos. `rows` holds each photo's header rows once read.
pub(crate) fn facts_of_many(
    photos: &[&Photo],
    culling: &[Culling],
    rows: &[Vec<(&'static str, String)>],
) -> Vec<(&'static str, String)> {
    let bytes = photos.iter().map(|photo| photo.size).sum();
    let picks = culling
        .iter()
        .filter(|culling| culling.flag == Flag::Pick)
        .count();
    let edited = culling.iter().filter(|culling| culling.edited).count();
    let distinct = |label: &str, cut: fn(&str) -> &str| {
        let found: BTreeSet<&str> = rows
            .iter()
            .filter_map(|rows| row(rows, label).map(cut))
            .collect();
        if found.is_empty() {
            MISSING.to_owned()
        } else {
            found.into_iter().collect::<Vec<_>>().join(", ")
        }
    };
    vec![
        ("Size", file_size(bytes)),
        ("Picks", picks.to_string()),
        ("Edited", edited.to_string()),
        ("Cameras", distinct("Body", |camera| camera)),
        (
            "Taken",
            distinct("Taken", |taken| taken.split(' ').next().unwrap_or(taken)),
        ),
    ]
}

/// The rating every photo shares, or `None` when they differ.
pub(crate) fn shared_rating(culling: &[Culling]) -> Option<u8> {
    let first = culling.first()?.rating;
    culling
        .iter()
        .all(|culling| culling.rating == first)
        .then_some(first)
}

pub(crate) fn shared_flag(culling: &[Culling]) -> Option<Flag> {
    let first = culling.first()?.flag;
    culling
        .iter()
        .all(|culling| culling.flag == first)
        .then_some(first)
}

impl Browser {
    pub(crate) fn inspecting(&self) -> bool {
        self.grid_menu.inspect.open && self.mode == Mode::Browse
    }

    pub(crate) fn toggle_inspect(&mut self, cx: &mut Context<Self>) {
        let inspect = &mut self.grid_menu.inspect;
        inspect.open = !inspect.open;
        if inspect.open {
            self.select_mode = false;
            self.selection.leave_multi_select();
        }
        cx.notify();
    }

    /// Escape closes the panel.
    pub(crate) fn stop_inspecting(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.inspecting() {
            return false;
        }
        self.grid_menu.inspect.open = false;
        cx.notify();
        true
    }

    pub(crate) fn inspected(&self) -> Vec<usize> {
        self.selection.targets()
    }

    /// Opens the one inspected photo, which a Ctrl-click may have left the cursor off.
    pub(crate) fn open_inspected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let [index] = self.inspected()[..] {
            self.choose(index, crate::selection::Extend::Replace, window, cx);
            self.show(Mode::Preview, cx);
        }
    }

    /// A click on a tile while the panel is open: Ctrl adds or removes, Shift ranges.
    pub(crate) fn inspect_click(
        &mut self,
        index: usize,
        modifiers: gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let extend = if modifiers.shift {
            crate::selection::Extend::Range
        } else if modifiers.secondary(cx) {
            crate::selection::Extend::Toggle
        } else {
            crate::selection::Extend::Replace
        };
        self.choose(index, extend, window, cx);
    }

    /// Reads the headers of the selected photos unless they are the ones already asked for.
    fn read_inspected(&mut self, cx: &mut Context<Self>) {
        let photos: Vec<Photo> = self
            .inspected()
            .into_iter()
            .filter_map(|index| self.photos.get(index).cloned())
            .collect();
        let paths: Vec<PathBuf> = photos.iter().map(|photo| photo.path.clone()).collect();
        let inspect = &mut self.grid_menu.inspect;
        if inspect.wanted == paths {
            return;
        }
        inspect.wanted = paths.clone();
        inspect.read = None;
        let read = cx.background_executor().spawn(async move {
            photos
                .iter()
                .map(|photo| info::read(photo).rows)
                .collect::<Vec<_>>()
        });
        inspect.reading = Some(cx.spawn(async move |this, cx| {
            let rows = read.await;
            let _ = this.update(cx, |this, cx| {
                this.grid_menu.inspect.read = Some(Read {
                    photos: paths,
                    rows,
                });
                cx.notify();
            });
        }));
    }

    /// The header rows of the selection, once they are the ones that were read.
    fn inspected_rows(&self, photos: &[&Photo]) -> &[Vec<(&'static str, String)>] {
        self.grid_menu
            .inspect
            .read
            .as_ref()
            .filter(|read| {
                read.photos.len() == photos.len()
                    && read
                        .photos
                        .iter()
                        .zip(photos)
                        .all(|(read, photo)| *read == photo.path)
            })
            .map_or(&[], |read| read.rows.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(name: &str, size: u64) -> Photo {
        Photo {
            path: PathBuf::from(name),
            name: name.to_owned(),
            kind: MediaKind::Raw,
            modified_ns: 0,
            size,
            sidecar: None,
        }
    }

    fn header(camera: &str, taken: &str) -> Vec<(&'static str, String)> {
        vec![
            ("Body", camera.to_owned()),
            ("Taken", taken.to_owned()),
            ("Lens", MISSING.to_owned()),
            ("Aperture", "f/8.0".to_owned()),
            ("Shutter", "1/500 s".to_owned()),
            ("ISO", "200".to_owned()),
        ]
    }

    #[test]
    fn one_photo_lists_its_facts_in_the_designs_order() {
        let facts = facts_of_one(
            &photo("DSCF4111.RAF", 40_000_000),
            &Culling {
                label: Some(maple_sidecar::ColorLabel::Red),
                ..Culling::default()
            },
            &header("Fujifilm X-T5", "2026-03-07 08:12:00"),
        );
        let value = |label| row(&facts, label).unwrap_or(MISSING).to_owned();
        assert_eq!(facts[0], ("Kind", "RAW".to_owned()));
        assert_eq!(value("Camera"), "Fujifilm X-T5");
        assert_eq!(value("Exposure"), "ISO 200  f/8.0  1/500 s");
        assert_eq!(value("Lens"), MISSING);
        assert_eq!(value("Label"), "Red");
        assert_eq!(value("Edits"), "None yet");
        assert_eq!(value("Size"), "40 MB");
    }

    #[test]
    fn several_photos_show_totals_and_what_they_share() {
        let (first, second) = (photo("a.dng", 100_000_000), photo("b.dng", 143_000_000));
        let culling = [
            Culling {
                flag: Flag::Pick,
                rating: 3,
                ..Culling::default()
            },
            Culling {
                rating: 2,
                edited: true,
                ..Culling::default()
            },
        ];
        let rows = [
            header("Fujifilm X-T5", "2026-03-07 08:12:00"),
            header("DJI Mavic 3 Pro", "2026-03-07 09:40:00"),
        ];
        let facts = facts_of_many(&[&first, &second], &culling, &rows);
        assert_eq!(
            facts,
            [
                ("Size", "243 MB".to_owned()),
                ("Picks", "1".to_owned()),
                ("Edited", "1".to_owned()),
                ("Cameras", "DJI Mavic 3 Pro, Fujifilm X-T5".to_owned()),
                ("Taken", "2026-03-07".to_owned()),
            ]
        );
        assert_eq!(shared_rating(&culling), None);
        assert_eq!(shared_rating(&culling[..1]), Some(3));
        assert_eq!(shared_flag(&culling), None);
    }
}
