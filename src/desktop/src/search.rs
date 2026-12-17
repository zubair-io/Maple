//! Narrowing the open folder, as the WinUI app's "Filter this folder" box and Options
//! flyout did: typed text matches a photo's file name, camera or lens, and the options
//! keep one file format or one colour label. The chips' rules apply first.
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::Arc,
};

use gpui::{AppContext, Context, Entity, Subscription, Task, Window};
use maple_sidecar::ColorLabel;

use crate::{app::Browser, culling::Culling, info, library::Photo, text_field::TextField};

pub(crate) const PLACEHOLDER: &str = "Filter this folder";
const BATCH: usize = 48;

#[derive(Default)]
pub(crate) struct Search {
    pub(crate) field: Option<Entity<TextField>>,
    watching: Vec<Subscription>,
    needle: String,
    pub(crate) options_open: bool,
    pub(crate) format: Option<String>,
    pub(crate) label: Option<ColorLabel>,
    /// Each photo's camera and lens, read from the files once text is typed.
    gear: HashMap<PathBuf, String>,
    pub(crate) reading: Option<Task<()>>,
}

pub(crate) fn format_of(photo: &Photo) -> String {
    photo
        .path
        .extension()
        .map(|extension| extension.to_string_lossy().to_uppercase())
        .unwrap_or_default()
}

/// The formats in the folder, listed only when there is more than one to choose from.
pub(crate) fn formats(photos: &[Photo]) -> Vec<String> {
    let found: BTreeSet<String> = photos.iter().map(format_of).collect();
    if found.len() > 1 {
        found.into_iter().collect()
    } else {
        Vec::new()
    }
}

impl Search {
    pub(crate) fn narrows(&self) -> bool {
        !self.needle.is_empty() || self.format.is_some() || self.label.is_some()
    }

    pub(crate) fn typed(&self) -> bool {
        !self.needle.is_empty()
    }

    pub(crate) fn keeps(&self, photo: &Photo, culling: &Culling) -> bool {
        let named = || {
            photo.name.to_lowercase().contains(&self.needle)
                || self
                    .gear
                    .get(&photo.path)
                    .is_some_and(|gear| gear.contains(&self.needle))
        };
        self.format
            .as_ref()
            .is_none_or(|format| *format == format_of(photo))
            && self.label.is_none_or(|label| culling.label == Some(label))
            && (self.needle.is_empty() || named())
    }

    fn unread(&self, photos: &[Photo]) -> Vec<Photo> {
        photos
            .iter()
            .filter(|photo| !self.gear.contains_key(&photo.path))
            .cloned()
            .collect()
    }

    fn clear(&mut self) {
        *self = Search {
            options_open: self.options_open,
            ..Search::default()
        };
    }
}

impl Browser {
    /// Puts the caret in the search field, making the field on first use.
    pub(crate) fn begin_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != crate::app::Mode::Browse || self.grid_menu.asking() {
            return;
        }
        let field = self.grid_menu.search.field.clone().unwrap_or_else(|| {
            let field = cx.new(|cx| TextField::new(PLACEHOLDER, String::new(), &self.theme, cx));
            let handle = field.read(cx).focus_handle();
            self.grid_menu.search.watching = vec![
                cx.observe(&field, |this, field, cx| {
                    let needle = field.read(cx).text().trim().to_lowercase();
                    if needle != this.grid_menu.search.needle {
                        this.grid_menu.search.needle = needle;
                        this.narrowed(cx);
                    }
                    cx.notify();
                }),
                cx.on_focus(&handle, window, |_, _, cx| cx.notify()),
                cx.on_blur(&handle, window, |_, _, cx| cx.notify()),
            ];
            self.grid_menu.search.field = Some(field.clone());
            field
        });
        field.update(cx, |field, cx| field.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn searching(&self, window: &Window, cx: &gpui::App) -> bool {
        self.grid_menu
            .search
            .field
            .as_ref()
            .is_some_and(|field| field.read(cx).focus_handle().is_focused(window))
    }

    /// Escape in the field: clears the text and gives the keys back to the grid.
    pub(crate) fn stop_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.searching(window, cx) {
            return false;
        }
        self.grid_menu.search.field = None;
        self.grid_menu.search.watching.clear();
        self.grid_menu.search.needle.clear();
        window.focus(&self.focus, cx);
        self.narrowed(cx);
        true
    }

    pub(crate) fn keep_format(&mut self, format: Option<String>, cx: &mut Context<Self>) {
        self.grid_menu.search.format = format;
        self.narrowed(cx);
    }

    pub(crate) fn keep_label(&mut self, label: Option<ColorLabel>, cx: &mut Context<Self>) {
        self.grid_menu.search.label = label;
        self.narrowed(cx);
    }

    /// Shows the grid again from the top under the new narrowing.
    fn narrowed(&mut self, cx: &mut Context<Self>) {
        self.regrid();
        self.read_gear(cx);
        cx.notify();
    }

    /// A newly opened folder starts unfiltered; the same folder listed again keeps its
    /// search, and what was read for files that are still there.
    pub(crate) fn search_follows(&mut self, folder: &std::path::Path, cx: &mut Context<Self>) {
        if self.folder.as_deref() != Some(folder) {
            self.grid_menu.search.clear();
            return;
        }
        let listed: std::collections::HashSet<&PathBuf> =
            self.photos.iter().map(|photo| &photo.path).collect();
        let search = &mut self.grid_menu.search;
        search.gear.retain(|path, _| listed.contains(path));
        if search
            .format
            .as_ref()
            .is_some_and(|format| !formats(&self.photos).contains(format))
        {
            search.format = None;
        }
        search.reading = None;
        self.read_gear(cx);
    }

    /// Reads the cameras and lenses in batches, so the matches fill in as they are found.
    fn read_gear(&mut self, cx: &mut Context<Self>) {
        let search = &self.grid_menu.search;
        if !search.typed() || search.reading.is_some() {
            return;
        }
        let unread: Arc<[Photo]> = search.unread(&self.photos).into();
        if unread.is_empty() {
            return;
        }
        self.grid_menu.search.reading = Some(cx.spawn(async move |this, cx| {
            for start in (0..unread.len()).step_by(BATCH) {
                let batch = unread.clone();
                let read = cx
                    .background_executor()
                    .spawn(async move {
                        batch[start..(start + BATCH).min(batch.len())]
                            .iter()
                            .map(|photo| (photo.path.clone(), info::gear(photo)))
                            .collect::<Vec<_>>()
                    })
                    .await;
                let alive = this.update(cx, |this, cx| {
                    this.grid_menu.search.gear.extend(read);
                    this.refilter();
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.grid_menu.search.reading = None;
                this.read_gear(cx);
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::MediaKind;

    fn photo(name: &str) -> Photo {
        Photo {
            path: PathBuf::from(name),
            name: name.to_owned(),
            kind: MediaKind::Raw,
            modified_ns: 0,
            size: 0,
            sidecar: None,
        }
    }

    fn search(needle: &str) -> Search {
        Search {
            needle: needle.to_owned(),
            ..Search::default()
        }
    }

    #[test]
    fn text_matches_the_name_the_camera_or_the_lens_in_any_case() {
        let beach = photo("Beach_0012.DNG");
        let mut typed = search("beach");
        assert!(typed.keeps(&beach, &Culling::default()));
        assert!(!typed.keeps(&photo("IMG_1.CR2"), &Culling::default()));
        typed.needle = "85mm".to_owned();
        assert!(!typed.keeps(&beach, &Culling::default()));
        typed
            .gear
            .insert(beach.path.clone(), "canon eos r5 rf 85mm f1.2".to_owned());
        assert!(typed.keeps(&beach, &Culling::default()));
    }

    #[test]
    fn options_keep_one_format_and_one_label() {
        let red = Culling {
            label: Some(ColorLabel::Red),
            ..Culling::default()
        };
        let only = Search {
            format: Some("CR2".to_owned()),
            label: Some(ColorLabel::Red),
            ..Search::default()
        };
        assert!(only.keeps(&photo("a.cr2"), &red));
        assert!(!only.keeps(&photo("a.dng"), &red));
        assert!(!only.keeps(&photo("a.cr2"), &Culling::default()));
        assert!(!Search::default().narrows());
        assert!(only.narrows());
    }

    #[test]
    fn formats_are_offered_only_when_the_folder_mixes_them() {
        assert!(formats(&[photo("a.dng"), photo("b.DNG")]).is_empty());
        assert_eq!(
            formats(&[photo("a.dng"), photo("b.cr2"), photo("c.jpg")]),
            ["CR2", "DNG", "JPG"]
        );
    }

    #[test]
    fn a_new_folder_forgets_the_search_but_keeps_the_options_row_open() {
        let mut typed = search("beach");
        typed.options_open = true;
        typed.format = Some("DNG".to_owned());
        typed.clear();
        assert!(!typed.narrows());
        assert!(typed.options_open);
    }
}
