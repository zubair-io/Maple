//! The sidebar's right-click menu on a folder, as the Mac's `FolderTreeRow`: New Folder
//! and Rename after asking for a name, Move to Trash after a confirmation, Reveal in
//! Finder, and Remove from list on a saved folder; with photos chosen, Move Selected Here
//! and Copy Selected Here lead it, a folder inside a saved one has Move Folder to…, and a
//! saved folder with a trash of Maple's own has Show Trash….
use std::path::{Path, PathBuf};

use gpui::{prelude::*, AnyElement, Context, MouseDownEvent, Pixels, Point, Task, Window};

use crate::{
    app::{Browser, Mode},
    commands::{ASKING_CONTEXT, CONTEXT},
    diag, finder,
    folder_moving::{self, FolderMoving},
    folder_naming::{Kind, Naming},
    maple_trash,
    overlays::{self, Dialog},
    photo_moving::{COPY_LABEL, MOVE_LABEL},
    relocate::Transfer,
    trash, trash_browser,
};

#[derive(Default)]
pub(crate) struct FolderMenu {
    open: Option<(PathBuf, Point<Pixels>)>,
    /// The open menu's folder is a saved one with a trash of Maple's own.
    has_trash: bool,
    confirming: Option<PathBuf>,
    trashing: Option<Task<()>>,
    pub(crate) naming: Option<Naming>,
    pub(crate) moving: Option<FolderMoving>,
    /// A folder being made, renamed or moved.
    pub(crate) renaming: Option<Task<()>>,
}

impl FolderMenu {
    pub(crate) fn close(&mut self) {
        self.open = None;
        self.confirming = None;
    }

    /// True while a folder is on its way to the trash, being made or being renamed.
    pub(crate) fn busy(&self) -> bool {
        self.trashing.is_some() || self.renaming.is_some()
    }

    /// True while a confirmation or a name waits for an answer.
    pub(crate) fn asking(&self) -> bool {
        self.confirming.is_some() || self.naming.is_some() || self.moving.is_some()
    }
}

#[derive(Clone, Copy)]
enum Item {
    MoveHere,
    CopyHere,
    NewFolder,
    Rename,
    MoveFolder,
    Trash,
    ShowTrash,
    Reveal,
    Remove,
}

impl Item {
    fn label(self) -> &'static str {
        match self {
            Item::MoveHere => MOVE_LABEL,
            Item::CopyHere => COPY_LABEL,
            Item::NewFolder => "New Folder",
            Item::Rename => "Rename\u{2026}",
            Item::MoveFolder => folder_moving::LABEL,
            Item::Trash => trash::LABEL,
            Item::ShowTrash => trash_browser::LABEL,
            Item::Reveal => finder::REVEAL_LABEL,
            Item::Remove => "Remove from list",
        }
    }
}

pub(crate) fn name_of(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn confirm_message(folder: &Path) -> String {
    let bin = if cfg!(target_os = "windows") {
        "Recycle Bin"
    } else {
        "Trash"
    };
    format!(
        "\u{201c}{}\u{201d} and everything inside it will move to the {bin}. \
         Recursive \u{2014} every asset and sidecar underneath goes too.",
        name_of(folder)
    )
}

impl Browser {
    pub(crate) fn key_context(&self, window: &Window, cx: &gpui::App) -> &'static str {
        if self.grid_menu.asking() || self.searching(window, cx) || self.tagging(window, cx) {
            ASKING_CONTEXT
        } else {
            CONTEXT
        }
    }

    pub(crate) fn open_folder_menu(
        &mut self,
        folder: &Path,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        self.close_menus();
        self.grid_menu.folders.open = Some((folder.to_path_buf(), event.position));
        self.grid_menu.folders.has_trash =
            self.tree.is_root(folder) && maple_trash::folder_of(folder).is_dir();
        cx.notify();
    }

    fn run_folder_item(
        &mut self,
        item: Item,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match item {
            Item::MoveHere => self.relocate_chosen(Transfer::Move, folder, window, cx),
            Item::CopyHere => self.relocate_chosen(Transfer::Copy, folder, window, cx),
            Item::NewFolder => self.ask_for_name(Kind::New, folder, window, cx),
            Item::Rename => self.ask_for_name(Kind::Rename, folder, window, cx),
            Item::MoveFolder => self.begin_folder_move(folder, window, cx),
            Item::Trash => self.grid_menu.folders.confirming = Some(folder.to_path_buf()),
            Item::ShowTrash => self.show_trash(folder, window, cx),
            Item::Reveal => finder::reveal(&[folder.to_path_buf()], cx),
            Item::Remove => self.remove_from_list(folder, window, cx),
        }
    }

    /// Takes a saved folder off the list; nothing on disk changes.
    pub(crate) fn remove_from_list(
        &mut self,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tree.remove_root(folder) {
            self.save_roots();
        }
        let orphaned = self
            .folder
            .as_deref()
            .is_some_and(|open| !self.tree.holds(open));
        if orphaned {
            self.open_what_is_left(window, cx);
        }
        cx.notify();
    }

    /// The Mac's cold-start pick once the open folder is gone: the first saved folder
    /// still on disk, else no folder at all.
    fn open_what_is_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.tree.roots().iter().find(|root| root.is_dir()).cloned();
        match next {
            Some(next) => self.open(&next, window, cx),
            None => self.close_folder(window, cx),
        }
    }

    fn close_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.release_folder(window);
        self.folder = None;
        self.photos = Vec::new().into();
        self.culling.clear();
        self.by_sidecar.clear();
        self.written_sidecars.clear();
        self.subfolders.clear();
        self.selection.clear();
        self.viewer.forget();
        self.error = None;
        self.retry = None;
        self.mode = Mode::Browse;
        self.refilter();
        window.set_window_title("Library \u{2014} All");
        if let Some(settings) = self.settings.as_ref() {
            if let Err(error) = settings.update(|settings| settings.last_folder = None) {
                diag::log(format!("settings: {error}"));
            }
        }
        cx.notify();
    }

    fn trash_folder(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.grid_menu.changing_files() {
            return;
        }
        if self
            .pending_writes
            .keys()
            .any(|sidecar| sidecar.starts_with(&folder))
        {
            self.error = Some("These photos are still saving. Try again in a moment.".into());
            cx.notify();
            return;
        }
        let root = self.tree.root_of(&folder);
        self.grid_menu.folders.trashing = Some(cx.spawn_in(window, async move |this, cx| {
            let moved = cx
                .background_executor()
                .spawn({
                    let folder = folder.clone();
                    async move {
                        trash::system_trash(&folder).or_else(|refused| {
                            root.and_then(|root| maple_trash::keep_folder(&folder, &root).ok())
                                .map(|_| ())
                                .ok_or(refused)
                        })
                    }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.grid_menu.folders.trashing = None;
                match moved {
                    Ok(()) => this.folder_left(&folder, window, cx),
                    Err(error) => {
                        diag::log(format!("trash {}: {error}", folder.display()));
                        this.error = Some(
                            format!(
                                "Couldn't move \u{201c}{}\u{201d} to the trash: {error}",
                                name_of(&folder)
                            )
                            .into(),
                        );
                    }
                }
                cx.notify();
            });
        }));
    }

    fn folder_left(&mut self, gone: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.tree.forget(gone) {
            self.save_roots();
        }
        let Some(open) = self.folder.clone() else {
            return;
        };
        if open.starts_with(gone) {
            self.open_what_is_left(window, cx);
        } else if gone.parent() == Some(open.as_path()) {
            self.refresh_subfolders(&open, cx);
        }
    }

    pub(crate) fn folder_overlays(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let menu = self
            .grid_menu
            .folders
            .open
            .clone()
            .map(|(folder, position)| {
                let takes_photos = !self.selection.is_empty()
                    && self.mode != Mode::Edit
                    && self.folder.as_deref() != Some(&*folder);
                let listed = [
                    (Item::MoveHere, takes_photos),
                    (Item::CopyHere, takes_photos),
                    (Item::NewFolder, true),
                    (Item::Rename, true),
                    (Item::MoveFolder, !self.tree.is_root(&folder)),
                    (Item::Trash, true),
                    (Item::ShowTrash, self.grid_menu.folders.has_trash),
                    (Item::Reveal, true),
                    (Item::Remove, self.tree.is_root(&folder)),
                ];
                let items = listed
                    .into_iter()
                    .filter(|(_, listed)| *listed)
                    .map(|(item, _)| {
                        let folder = folder.clone();
                        let chosen: overlays::Chosen =
                            Box::new(cx.listener(move |this, _, window, cx| {
                                this.grid_menu.folders.open = None;
                                this.run_folder_item(item, &folder, window, cx);
                                cx.notify();
                            }));
                        (item.label(), chosen)
                    })
                    .collect();
                overlays::menu(
                    "folder-context-menu",
                    "Folder",
                    position,
                    &self.theme,
                    items,
                    cx.listener(|this, _, _, cx| {
                        this.grid_menu.folders.open = None;
                        cx.notify();
                    }),
                )
                .into_any_element()
            });
        let dialog = self.grid_menu.folders.confirming.clone().map(|folder| {
            let browser = cx.entity().downgrade();
            let cancel = {
                let browser = browser.clone();
                move |_: &mut Window, cx: &mut gpui::App| {
                    let _ = browser.update(cx, |this, cx| {
                        this.grid_menu.folders.confirming = None;
                        cx.notify();
                    });
                }
            };
            let asked = Dialog {
                title: trash::LABEL.into(),
                message: confirm_message(&folder).into(),
                field: None,
                action: trash::LABEL.into(),
                destructive: true,
                enabled: true,
            };
            overlays::dialog(asked, &self.theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| {
                    this.grid_menu.folders.confirming = None;
                    this.trash_folder(folder.clone(), window, cx);
                    cx.notify();
                });
            })
            .into_any_element()
        });
        menu.into_iter()
            .chain(dialog)
            .chain(self.naming_dialog(window, cx))
            .chain(self.photo_naming_dialog(window, cx))
            .chain(self.photo_moving_sheet(window, cx))
            .chain(self.folder_moving_sheet(window, cx))
            .chain(self.batch_rename_sheet(window, cx))
            .chain(self.export_sheet(window, cx))
            .chain(self.pasting_sheet(window, cx))
            .chain(self.trash_browser_sheet(window, cx))
            .chain(self.preferences_sheet(window, cx))
            .chain(self.keywords_sheet(window, cx))
            .chain(self.panorama_sheet(window, cx))
            .chain([self.announcements()])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_confirmation_names_the_folder_and_where_it_goes() {
        let message = confirm_message(Path::new("/photos/2025/Maui"));
        assert!(message.starts_with("\u{201c}Maui\u{201d} and everything inside it"));
        assert!(message.contains(if cfg!(target_os = "windows") {
            "Recycle Bin"
        } else {
            "the Trash"
        }));
    }
}
