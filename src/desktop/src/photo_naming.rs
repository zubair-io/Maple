//! Renaming a photo, as the Mac app does (`AppShell+AssetRename`, `MuiInlineRenameField`):
//! the whole file name is edited, in place in Preview's Info panel and in a dialog over
//! the grid, whose tiles carry no names. Enter renames, Escape cancels, and a changed
//! file extension has to be confirmed first.
use std::path::{Path, PathBuf};

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Entity, SharedString, Subscription,
    Task, Window,
};
use raw_core::filename::validate_filename;

use crate::{
    app::{Browser, Mode},
    diag,
    folder_menu::name_of,
    folder_naming::INVALID_NAME,
    overlays::{self, Dialog},
    relocate::{relocate, Collision, Transfer},
    text_field::{Submit, TextField},
    theme,
};

const EXTENSION_WARNING: &str =
    "Changing the file extension doesn't convert the file \u{2014} it stays the same format.";
const STILL_SAVING: &str = "This photo is still saving. Try again in a moment.";

pub(crate) struct Naming {
    photo: PathBuf,
    field: Entity<TextField>,
    /// The name whose changed extension waits for "Rename Anyway".
    unconfirmed: Option<String>,
    error: Option<SharedString>,
    _typed: Subscription,
}

/// The name being asked for, and the rename still moving files.
#[derive(Default)]
pub(crate) struct PhotoNaming {
    asked: Option<Naming>,
    renaming: Option<Task<()>>,
}

impl PhotoNaming {
    pub(crate) fn asking(&self) -> bool {
        self.asked.is_some()
    }

    /// One rename at a time, and nothing else may write beside it.
    pub(crate) fn busy(&self) -> bool {
        self.renaming.is_some()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Submission {
    Ignore,
    Cancel,
    ConfirmExtension(String),
    Commit(String),
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// A name that had no extension has none to lose, so it never asks.
pub(crate) fn extension_changed(original: &str, proposed: &str) -> bool {
    let had = extension(original);
    !had.is_empty() && extension(proposed) != had
}

fn submission(original: &str, draft: &str) -> Submission {
    let name = draft.trim();
    if name.is_empty() {
        Submission::Ignore
    } else if name == original {
        Submission::Cancel
    } else if extension_changed(original, name) {
        Submission::ConfirmExtension(name.to_owned())
    } else {
        Submission::Commit(name.to_owned())
    }
}

impl Naming {
    /// The warning stands only while the field still holds the name it was raised for.
    fn warns(&self, cx: &gpui::App) -> bool {
        self.unconfirmed.as_deref() == Some(self.field.read(cx).text().trim())
    }
}

impl Browser {
    /// F2: the one chosen photo, as the Mac's grid renames only a single selection.
    pub(crate) fn rename_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = match self.selection.targets().as_slice() {
            [index] => self.photos.get(*index).map(|photo| photo.path.clone()),
            _ => None,
        };
        if let Some(photo) = chosen {
            self.ask_for_photo_name(&photo, window, cx);
        }
    }

    pub(crate) fn ask_for_photo_name(
        &mut self,
        photo: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = &self.grid_menu;
        let busy = menu.changing_files() || menu.folders.asking();
        if busy || self.mode == Mode::Edit {
            return;
        }
        if self.mode == Mode::Preview && !self.viewer.info_open {
            self.toggle_info(cx);
        }
        let field = cx.new(|cx| TextField::new("Filename", name_of(photo), &self.theme, cx));
        field.update(cx, |field, cx| field.focus(window, cx));
        self.grid_menu.naming.asked = Some(Naming {
            photo: photo.to_path_buf(),
            _typed: cx.observe(&field, |_, _, cx| cx.notify()),
            field,
            unconfirmed: None,
            error: None,
        });
        cx.notify();
    }

    /// Takes the field down and gives the keys back to the window. True when one was up.
    pub(crate) fn stop_photo_naming(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let stopped = self.grid_menu.naming.asked.take().is_some();
        if stopped {
            window.focus(&self.focus, cx);
            cx.notify();
        }
        stopped
    }

    /// Enter asks before a changed extension; only "Rename Anyway" confirms it.
    fn submit_photo_name(&mut self, confirmed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.grid_menu.naming.asked.as_mut() else {
            return;
        };
        let draft = naming.field.read(cx).text().to_owned();
        match submission(&name_of(&naming.photo), &draft) {
            Submission::Ignore => {}
            Submission::Cancel => {
                self.stop_photo_naming(window, cx);
            }
            Submission::ConfirmExtension(name) if !confirmed => {
                naming.unconfirmed = Some(name);
                naming.error = None;
                cx.notify();
            }
            Submission::ConfirmExtension(name) | Submission::Commit(name) => {
                self.commit_photo_name(name, window, cx)
            }
        }
    }

    fn commit_photo_name(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.grid_menu.naming.busy() {
            return;
        }
        let Some(naming) = self.grid_menu.naming.asked.as_mut() else {
            return;
        };
        naming.unconfirmed = None;
        let photo = naming.photo.clone();
        let saving = self
            .photos
            .iter()
            .find(|listed| listed.path == photo)
            .and_then(|listed| listed.sidecar_target())
            .is_some_and(|sidecar| self.pending_writes.contains_key(&sidecar));
        let refusal = if validate_filename(&name).is_err() {
            Some(INVALID_NAME)
        } else if saving {
            Some(STILL_SAVING)
        } else {
            None
        };
        let Some(folder) = photo.parent().map(Path::to_path_buf) else {
            return;
        };
        if let Some(refusal) = refusal {
            naming.error = Some(refusal.into());
            cx.notify();
            return;
        }
        naming.error = None;
        let mode = self.mode;
        self.grid_menu.naming.renaming = Some(cx.spawn_in(window, async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn({
                    let (photo, folder) = (photo.clone(), folder.clone());
                    async move {
                        relocate(
                            &photo,
                            &folder,
                            Some(&name),
                            Transfer::Move,
                            Collision::Fail,
                        )
                    }
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.grid_menu.naming.renaming = None;
                match done {
                    Ok(renamed) => {
                        for left in &renamed.left_behind {
                            diag::log(format!("rename: still there: {left}"));
                        }
                        this.stop_photo_naming(window, cx);
                        let wide = this.grid_menu.arranging.scope != crate::scope::Scope::Folder;
                        let listed = |open: &PathBuf| wide || *open == folder;
                        if let Some(open) = this.folder.clone().filter(listed) {
                            this.open(&open, window, cx);
                            let landed = this
                                .photos
                                .iter()
                                .position(|listed| listed.path == renamed.photo);
                            if let Some(index) = landed {
                                this.select(index, window, cx);
                                this.show(mode, cx);
                            }
                        }
                        if let Some(left) = renamed.left_behind.first() {
                            this.error =
                                Some(format!("Renamed, but the old file stayed: {left}").into());
                        }
                    }
                    Err(refused) => {
                        diag::log(format!("rename {}: {refused}", photo.display()));
                        match this.grid_menu.naming.asked.as_mut() {
                            Some(naming) => naming.error = Some(refused.to_string().into()),
                            None => {
                                this.error = Some(
                                    format!(
                                        "Couldn't rename \u{201c}{}\u{201d}: {refused}",
                                        name_of(&photo)
                                    )
                                    .into(),
                                )
                            }
                        }
                    }
                }
                cx.notify();
            });
        }));
    }

    /// The Info panel's file name: double-click to rename it in place.
    pub(crate) fn filename_row(&self, name: String, cx: &mut Context<Self>) -> AnyElement {
        let editing = self
            .grid_menu
            .naming
            .asked
            .as_ref()
            .filter(|naming| self.mode == Mode::Preview && name_of(&naming.photo) == name);
        let Some(naming) = editing else {
            return div()
                .id("info-filename-display")
                .aria_label("Filename")
                .text_size(px(12.0))
                .line_clamp(2)
                .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                    let chosen = this
                        .selection
                        .cursor()
                        .and_then(|index| this.photos.get(index))
                        .map(|photo| photo.path.clone());
                    if let (2, Some(photo)) = (event.click_count(), chosen) {
                        this.ask_for_photo_name(&photo, window, cx);
                    }
                }))
                .child(name)
                .into_any_element();
        };
        let theme = &self.theme;
        let plain = |id: &'static str| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(id)
                .cursor_pointer()
                .child(id)
        };
        let warning =
            naming.warns(cx).then(|| {
                div()
                    .id("info-filename-extension-warning")
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .text_size(px(13.0))
                    .child(div().text_color(theme.ink_muted).child(EXTENSION_WARNING))
                    .child(
                        div()
                            .flex()
                            .gap(px(theme::space(1)))
                            .child(plain("Cancel").text_color(theme.ink_muted).on_click(
                                cx.listener(|this, _, _, cx| {
                                    if let Some(naming) = this.grid_menu.naming.asked.as_mut() {
                                        naming.unconfirmed = None;
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(
                                plain("Rename Anyway")
                                    .text_color(theme::ui_token("primary"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_photo_name(true, window, cx)
                                    })),
                            ),
                    )
            });
        let error = naming.error.clone().map(|error| {
            div()
                .id("info-filename-error")
                .text_size(px(13.0))
                .text_color(theme.error_text)
                .child(error)
        });
        div()
            .id("info-panel-filename")
            .flex()
            .flex_col()
            .gap(px(6.0))
            .on_action(
                cx.listener(|this, _: &Submit, window, cx| {
                    this.submit_photo_name(false, window, cx)
                }),
            )
            .child(naming.field.clone())
            .children(error)
            .children(warning)
            .into_any_element()
    }

    /// Over the grid the name is asked for in a dialog.
    pub(crate) fn photo_naming_dialog(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let naming = self.grid_menu.naming.asked.as_ref()?;
        let warns = naming.warns(cx);
        let message = match &naming.error {
            Some(error) => error.clone(),
            None if warns => EXTENSION_WARNING.into(),
            None => SharedString::default(),
        };
        let browser = cx.entity().downgrade();
        let cancel = {
            let browser = browser.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                let _ = browser.update(cx, |this, cx| this.stop_photo_naming(window, cx));
            }
        };
        let field =
            div()
                .on_action(cx.listener(|this, _: &Submit, window, cx| {
                    this.submit_photo_name(false, window, cx)
                }))
                .child(naming.field.clone())
                .into_any_element();
        let asked = Dialog {
            title: "Rename Photo".into(),
            message,
            field: Some(field),
            action: if warns { "Rename Anyway" } else { "Rename" }.into(),
            destructive: false,
            enabled: !naming.field.read(cx).text().trim().is_empty(),
        };
        Some(
            overlays::dialog(asked, &self.theme, window, cancel, move |window, cx| {
                let _ = browser.update(cx, |this, cx| this.submit_photo_name(warns, window, cx));
            })
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_submitted_name_is_trimmed_and_an_unchanged_one_cancels() {
        assert_eq!(submission("IMG_1.dng", "   "), Submission::Ignore);
        assert_eq!(submission("IMG_1.dng", " IMG_1.dng\n"), Submission::Cancel);
        assert_eq!(
            submission("IMG_1.dng", " Beach.dng "),
            Submission::Commit("Beach.dng".into())
        );
    }

    #[test]
    fn a_changed_extension_asks_first_unless_there_was_none_to_lose() {
        assert_eq!(
            submission("IMG_1.dng", "IMG_1.jpg"),
            Submission::ConfirmExtension("IMG_1.jpg".into())
        );
        assert_eq!(
            submission("IMG_1.dng", "IMG_1"),
            Submission::ConfirmExtension("IMG_1".into())
        );
        assert_eq!(
            submission("IMG_1.dng", "Beach.DNG"),
            Submission::Commit("Beach.DNG".into())
        );
        assert_eq!(
            submission("README", "README.txt"),
            Submission::Commit("README.txt".into())
        );
    }
}
