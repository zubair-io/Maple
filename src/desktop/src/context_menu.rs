//! The grid's right-click menu, as the Mac app's (`BrowseGrid` context menu): Copy and
//! Rename…, Move to Trash and Reveal in Finder. Rename… is for one photo; the others act on
//! the selection when the photo is part of a larger one.
use gpui::{prelude::*, Context, MouseDownEvent, Pixels, Point, Window};

use std::collections::HashSet;

use crate::{
    app::{Browser, Mode},
    diag, finder,
    library::MediaKind,
    overlays, trash,
};

#[cfg(target_os = "macos")]
fn publish(staged: &[std::path::PathBuf]) -> bool {
    finder::publish(staged)
}

/// Only the Mac has a Copy item.
#[cfg(not(target_os = "macos"))]
fn publish(_staged: &[std::path::PathBuf]) -> bool {
    false
}

/// Where the menu is open (the photo and the click), and the Copy still staging files.
#[derive(Default)]
pub(crate) struct GridMenu {
    /// Kept by path, so a menu left open across a folder change can't reach another photo.
    pub(crate) open: Option<(std::path::PathBuf, Point<Pixels>)>,
    copying: Option<gpui::Task<()>>,
    /// One batch at a time: a second would plan against files the first is still moving.
    pub(crate) trashing: Option<gpui::Task<()>>,
    pub(crate) folders: crate::folder_menu::FolderMenu,
    pub(crate) naming: crate::photo_naming::PhotoNaming,
    pub(crate) moving: crate::photo_moving::PhotoMoving,
    pub(crate) batch: Option<crate::batch_rename_sheet::BatchRename>,
    pub(crate) export: Option<crate::export_sheet::Exporting>,
    pub(crate) settings: crate::transfer_sheet::Settings,
    pub(crate) trash_browser: Option<crate::trash_browser::TrashBrowser>,
    pub(crate) preferences: Option<crate::preferences::Preferences>,
    pub(crate) keywords: Option<crate::keywords_sheet::Keywords>,
    pub(crate) search: crate::search::Search,
    pub(crate) sort: crate::sort::Sorting,
    pub(crate) presets: Option<crate::presets_sheet::Presets>,
    pub(crate) panorama: Option<crate::panorama_sheet::Merging>,
    pub(crate) inspect: crate::inspect::Inspect,
    /// The folder shown as a list instead of a grid.
    pub(crate) list: bool,
    /// The last result told to a screen reader.
    pub(crate) said: gpui::SharedString,
}

impl GridMenu {
    pub(crate) fn sorted(saved: Option<&str>) -> Self {
        Self {
            sort: crate::sort::Sorting::saved(saved),
            ..Self::default()
        }
    }

    /// True while photos or folders are being trashed, renamed or moved.
    pub(crate) fn changing_files(&self) -> bool {
        self.trashing.is_some()
            || self.folders.busy()
            || self.naming.busy()
            || self.moving.busy()
            || self.batch.as_ref().is_some_and(|batch| batch.busy())
            || self.settings.busy()
            || self
                .keywords
                .as_ref()
                .is_some_and(|keywords| keywords.busy())
            || self.panorama.as_ref().is_some_and(|merging| merging.busy())
            || self
                .trash_browser
                .as_ref()
                .is_some_and(|browser| browser.busy())
    }

    /// True while a sheet or a dialog waits for an answer and holds the keys.
    pub(crate) fn asking(&self) -> bool {
        self.folders.asking()
            || self.naming.asking()
            || self.moving.asking()
            || self.batch.is_some()
            || self.export.is_some()
            || self.settings.pasting.is_some()
            || self.trash_browser.is_some()
            || self.preferences.is_some()
            || self.keywords.is_some()
            || self.presets.is_some()
            || self.panorama.is_some()
    }
}

/// Copy is listed only on the Mac, where the files reach the pasteboard.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy)]
enum Item {
    Copy,
    Rename,
    Export,
    Trash,
    Reveal,
}

impl Item {
    fn label(self) -> &'static str {
        match self {
            Item::Copy => "Copy",
            Item::Rename => "Rename\u{2026}",
            Item::Export => crate::export_sheet::LABEL,
            Item::Trash => trash::LABEL,
            Item::Reveal => finder::REVEAL_LABEL,
        }
    }
}

const ITEMS: &[Item] = if cfg!(target_os = "macos") {
    &[
        Item::Copy,
        Item::Rename,
        Item::Export,
        Item::Trash,
        Item::Reveal,
    ]
} else {
    &[Item::Rename, Item::Export, Item::Trash, Item::Reveal]
};

impl Browser {
    pub(crate) fn open_context_menu(
        &mut self,
        index: usize,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        if let Some(photo) = self.photos.get(index) {
            self.grid_menu.open = Some((photo.path.clone(), event.position));
        }
        cx.notify();
    }

    /// Closes the title row's menu and the photo menu, on Escape or a change of screen.
    pub(crate) fn close_menus(&mut self) {
        self.title_menu = None;
        self.grid_menu.open = None;
        self.grid_menu.folders.close();
    }

    /// The photos a menu item acts on, in grid order: the selection when the photo is one
    /// of several selected, else the photo alone. None once the photo has left the grid.
    pub(crate) fn context_targets(
        &self,
        photo: &std::path::Path,
    ) -> Vec<(std::path::PathBuf, bool)> {
        let Some(index) = self.shown.iter().copied().find(|&index| {
            self.photos
                .get(index)
                .is_some_and(|shown| shown.path == photo)
        }) else {
            return Vec::new();
        };
        let targets: Vec<usize> = if self.selection.contains(index) && self.selection.len() > 1 {
            self.shown
                .iter()
                .copied()
                .filter(|&shown| self.selection.contains(shown))
                .collect()
        } else {
            vec![index]
        };
        targets
            .into_iter()
            .filter_map(|index| self.photos.get(index))
            .map(|photo| (photo.path.clone(), photo.kind == MediaKind::Raw))
            .collect()
    }

    fn run_context_item(
        &mut self,
        item: Item,
        photo: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let targets = self.context_targets(photo);
        if targets.is_empty() {
            return;
        }
        match item {
            Item::Rename => self.ask_for_photo_name(photo, window, cx),
            Item::Export => {
                let paths: Vec<_> = targets.into_iter().map(|(path, _)| path).collect();
                self.export_photos(&paths, cx);
            }
            Item::Trash => self.trash(targets, window, cx),
            Item::Reveal => {
                let paths: Vec<_> = targets.into_iter().map(|(path, _)| path).collect();
                finder::reveal(&paths, cx);
            }
            Item::Copy => {
                self.grid_menu.copying = Some(cx.spawn(async move |this, cx| {
                    let staged = cx
                        .background_executor()
                        .spawn(async move { finder::stage(&finder::with_companions(&targets)) })
                        .await;
                    let failure = match staged {
                        Ok((batch, staged)) => {
                            let published = publish(&staged);
                            let kept = published.then_some(batch.clone());
                            cx.background_executor()
                                .spawn(async move {
                                    match kept {
                                        Some(batch) => finder::clear_staged_before(&batch),
                                        None => {
                                            let _ = std::fs::remove_dir_all(batch);
                                        }
                                    }
                                })
                                .detach();
                            (!published).then(|| {
                                "The photos couldn't be copied to the clipboard.".to_owned()
                            })
                        }
                        Err(error) => Some(format!("The photos couldn't be copied: {error}")),
                    };
                    if let Some(failure) = failure {
                        diag::log(format!("copy: {failure}"));
                        let _ = this.update(cx, |this, cx| {
                            this.error = Some(failure.into());
                            cx.notify();
                        });
                    }
                }));
            }
        }
    }

    /// The Delete key: the chosen photos, as the Mac's grid and Preview do.
    pub(crate) fn trash_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self
            .selection
            .targets()
            .into_iter()
            .filter_map(|index| self.photos.get(index))
            .map(|photo| (photo.path.clone(), photo.kind == MediaKind::Raw))
            .collect();
        self.trash(targets, window, cx);
    }

    /// The photo the cursor lands on once `leaving` have gone: the next one shown, else
    /// the one before.
    pub(crate) fn neighbour_of(
        &self,
        leaving: &HashSet<&std::path::Path>,
    ) -> Option<std::path::PathBuf> {
        let last = self
            .shown
            .iter()
            .rposition(|&index| leaving.contains(self.photos[index].path.as_path()))?;
        let stays = |index: &&usize| !leaving.contains(self.photos[**index].path.as_path());
        self.shown[last..]
            .iter()
            .find(stays)
            .or_else(|| self.shown[..last].iter().rev().find(stays))
            .map(|&index| self.photos[index].path.clone())
    }

    /// Photos leave the grid only once the trash has them; the rest stay, with the reason.
    fn trash(
        &mut self,
        targets: Vec<(std::path::PathBuf, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        // The editor holds the photo's sidecar open; trashing waits until it closes.
        let busy = self.grid_menu.changing_files() || self.grid_menu.asking();
        if targets.is_empty() || busy || self.mode == Mode::Edit {
            return;
        }
        let saving = self
            .photos
            .iter()
            .filter(|photo| targets.iter().any(|(target, _)| *target == photo.path))
            .filter_map(|photo| photo.sidecar_target())
            .any(|sidecar| self.pending_writes.contains_key(&sidecar));
        if saving {
            self.error = Some("These photos are still saving. Try again in a moment.".into());
            cx.notify();
            return;
        }
        let leaving: HashSet<&std::path::Path> =
            targets.iter().map(|(path, _)| path.as_path()).collect();
        let next = self.neighbour_of(&leaving);
        let asked = leaving.len();
        let mode = match self.mode {
            Mode::Edit => Mode::Preview,
            mode => mode,
        };
        let root = self.tree.root_of(&folder);
        self.grid_menu.trashing = Some(cx.spawn_in(window, async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(
                    async move { trash::send(&finder::with_companions(&targets), root.as_deref()) },
                )
                .await;
            for failure in &outcome.failures {
                diag::log(format!("trash: {failure}"));
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.grid_menu.trashing = None;
                this.announce(match outcome.failures.len() {
                    0 => format!("{} moved to the trash", crate::announce::photos(asked)),
                    1 => "1 file could not be moved to the trash".to_owned(),
                    stayed => format!("{stayed} files could not be moved to the trash"),
                });
                if !outcome.trashed.is_empty() && this.folder.as_deref() == Some(&*folder) {
                    this.open(&folder, window, cx);
                    let landed = next
                        .and_then(|next| this.photos.iter().position(|photo| photo.path == next));
                    if let Some(index) = landed {
                        this.select(index, window, cx);
                        this.show(mode, cx);
                    }
                }
                if let Some(first) = outcome.failures.first() {
                    let others = outcome.failures.len() - 1;
                    this.error = Some(
                        match others {
                            0 => format!("Couldn't move to the trash: {first}"),
                            _ => format!("Couldn't move to the trash: {first}, and {others} more"),
                        }
                        .into(),
                    );
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn context_menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.mode != Mode::Browse {
            return None;
        }
        let (photo, position) = self.grid_menu.open.clone()?;
        let targets = self.context_targets(&photo).len();
        if targets == 0 {
            return None;
        }
        let items = ITEMS
            .iter()
            .filter(|item| targets == 1 || !matches!(item, Item::Rename))
            .map(|&item| {
                let photo = photo.clone();
                let chosen: overlays::Chosen = Box::new(cx.listener(move |this, _, window, cx| {
                    this.grid_menu.open = None;
                    this.run_context_item(item, &photo, window, cx);
                    cx.notify();
                }));
                (item.label(), chosen)
            })
            .collect();
        Some(overlays::menu(
            "grid-context-menu",
            "Photo",
            position,
            &self.theme,
            items,
            cx.listener(|this, _, _, cx| {
                this.grid_menu.open = None;
                cx.notify();
            }),
        ))
    }
}
