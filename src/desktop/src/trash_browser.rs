//! Show Trash…, as the Mac's `TrashBrowserSheet` for a share: what Maple's own trash on
//! a saved folder holds, newest first, each with Restore and Delete Permanently.
use std::path::{Path, PathBuf};

use gpui::{accesskit::Role, div, prelude::*, px, AnyElement, Context, SharedString, Task, Window};

use crate::{
    app::Browser,
    chrome::hairline,
    diag,
    folder_menu::name_of,
    folders,
    icons::icon,
    maple_trash::{self, Day, Trashed},
    overlays::{self, Dialog},
    theme,
};

pub(crate) const LABEL: &str = "Show Trash\u{2026}";
const DELETE_LABEL: &str = "Delete Permanently";
const LIST_HEIGHT: f32 = 320.0;

pub(crate) struct TrashBrowser {
    root: PathBuf,
    /// None while the trash is being read.
    items: Option<Vec<Trashed>>,
    error: Option<SharedString>,
    confirming: Option<Trashed>,
    /// The item on its way back or out, with the work moving it.
    working: Option<(PathBuf, Task<()>)>,
    _reading: Task<()>,
}

impl TrashBrowser {
    pub(crate) fn busy(&self) -> bool {
        self.working.is_some()
    }
}

#[derive(Clone, Copy)]
enum Change {
    Restore,
    Delete,
}

/// Where the item was and when it went: `2025/Maui · Trashed Dec 17, 2026`.
fn detail(item: &Trashed) -> String {
    let folder = item
        .original
        .parent()
        .map(|folder| folder.to_string_lossy().replace('\\', "/"))
        .filter(|folder| !folder.is_empty());
    let trashed = item.day.map(|day| format!("Trashed {}", day.label()));
    folder
        .into_iter()
        .chain(trashed)
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

fn failure(change: Change, item: &Trashed, reason: &str) -> String {
    let name = item.name();
    match change {
        Change::Restore => format!("Couldn't restore \u{201c}{name}\u{201d}: {reason}"),
        Change::Delete => {
            format!("Couldn't permanently delete \u{201c}{name}\u{201d}: {reason}")
        }
    }
}

impl Browser {
    pub(crate) fn show_trash(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let read = cx.background_executor().spawn({
            let root = root.to_path_buf();
            async move {
                maple_trash::sweep(&root, Day::today());
                maple_trash::list(&root)
            }
        });
        let reading = cx.spawn_in(window, async move |this, cx| {
            let items = read.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(browser) = this.grid_menu.trash_browser.as_mut() {
                    browser.items = Some(items);
                }
                cx.notify();
            });
        });
        self.grid_menu.trash_browser = Some(TrashBrowser {
            root: root.to_path_buf(),
            items: None,
            error: None,
            confirming: None,
            working: None,
            _reading: reading,
        });
        cx.notify();
    }

    /// Escape takes back a Delete Permanently question, else closes the sheet; an item
    /// already moving finishes first. True when the sheet was up.
    pub(crate) fn stop_trash_browser(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(browser) = self.grid_menu.trash_browser.as_mut() else {
            return false;
        };
        if browser.confirming.take().is_none() && !browser.busy() {
            self.grid_menu.trash_browser = None;
        }
        cx.notify();
        true
    }

    fn change_trashed(
        &mut self,
        change: Change,
        item: Trashed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.grid_menu.changing_files() {
            return;
        }
        let Some(browser) = self.grid_menu.trash_browser.as_mut() else {
            return;
        };
        let root = browser.root.clone();
        let changed = cx.background_executor().spawn({
            let (path, root) = (item.path.clone(), root.clone());
            async move {
                match change {
                    Change::Restore => maple_trash::restore(&path, &root).map(Some),
                    Change::Delete => maple_trash::delete(&path, &root).map(|()| None),
                }
            }
        });
        let path = item.path.clone();
        let work = cx.spawn_in(window, async move |this, cx| {
            let changed = changed.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(browser) = this.grid_menu.trash_browser.as_mut() else {
                    return;
                };
                browser.working = None;
                match changed {
                    Ok(restored) => {
                        browser.error = None;
                        if let Some(items) = browser.items.as_mut() {
                            items.retain(|listed| listed.path != item.path);
                        }
                        if let Some(restored) = restored {
                            this.trashed_restored(&restored, &root, window, cx);
                        }
                    }
                    Err(reason) => {
                        diag::log(format!("trash {}: {reason}", item.path.display()));
                        browser.error = Some(failure(change, &item, &reason).into());
                    }
                }
                cx.notify();
            });
        });
        browser.working = Some((path, work));
        cx.notify();
    }

    /// The tree and the open folder take up a photo that is back.
    fn trashed_restored(
        &mut self,
        restored: &Path,
        root: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = restored.parent() else {
            return;
        };
        let above = folder
            .ancestors()
            .skip(1)
            .take_while(|above| above.starts_with(root))
            .map(Path::to_path_buf)
            .collect();
        self.list_folders(above, cx);
        match self.folder.clone() {
            Some(open) if open == folder => self.open(&open, window, cx),
            Some(open) if folder.starts_with(&open) => {
                self.subfolders = folders::subfolders(&open);
            }
            _ => {}
        }
    }

    pub(crate) fn trash_browser_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let browser = self.grid_menu.trash_browser.as_ref()?;
        let theme = &self.theme;
        if let Some(item) = browser.confirming.clone() {
            let weak = cx.entity().downgrade();
            let cancel = {
                let weak = weak.clone();
                move |_: &mut Window, cx: &mut gpui::App| {
                    let _ = weak.update(cx, |this, cx| {
                        this.stop_trash_browser(cx);
                    });
                }
            };
            let asked = Dialog {
                title: DELETE_LABEL.into(),
                message: format!(
                    "\u{201c}{}\u{201d} will be permanently deleted and cannot be recovered.",
                    item.name()
                )
                .into(),
                field: None,
                action: DELETE_LABEL.into(),
                destructive: true,
                enabled: true,
            };
            let confirmed = move |window: &mut Window, cx: &mut gpui::App| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(browser) = this.grid_menu.trash_browser.as_mut() {
                        browser.confirming = None;
                    }
                    this.change_trashed(Change::Delete, item.clone(), window, cx);
                });
            };
            return Some(
                overlays::dialog(asked, theme, window, cancel, confirmed).into_any_element(),
            );
        }
        let button = |id: (&'static str, usize), label: &'static str| {
            hairline(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .flex_none()
                    .px(px(theme::space(2)))
                    .py(px(theme::space(1)))
                    .rounded(px(theme::radius("control")))
                    .border_color(theme.line)
                    .text_size(px(13.0))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::ui_token("surface_hover"))),
            )
        };
        let muted = |text: &'static str| {
            div()
                .py(px(theme::space(3)))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(theme::space(1)))
                .text_size(px(13.0))
                .text_color(theme.ink_muted)
                .child(icon("delete", 36.0, theme.ink_muted))
                .child(text)
                .into_any_element()
        };
        let content = match browser.items.as_deref() {
            None => muted("Reading the trash\u{2026}"),
            Some([]) => muted("Trash is empty"),
            Some(items) => {
                let rows = items.iter().enumerate().map(|(index, item)| {
                    let moving = browser
                        .working
                        .as_ref()
                        .is_some_and(|(path, _)| *path == item.path);
                    let restore = {
                        let item = item.clone();
                        cx.listener(move |this, _, window, cx| {
                            this.change_trashed(Change::Restore, item.clone(), window, cx)
                        })
                    };
                    let ask = {
                        let item = item.clone();
                        cx.listener(move |this, _, _, cx| {
                            if let Some(browser) = this.grid_menu.trash_browser.as_mut() {
                                browser.confirming = Some(item.clone());
                            }
                            cx.notify();
                        })
                    };
                    div()
                        .id(("trashed", index))
                        .role(Role::ListItem)
                        .aria_label(item.name())
                        .flex()
                        .items_center()
                        .gap(px(theme::space(1)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().truncate().text_size(px(13.0)).child(item.name()))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(11.0))
                                        .text_color(theme.ink_muted)
                                        .child(detail(item)),
                                ),
                        )
                        .map(|row| {
                            if moving {
                                row.child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(theme.ink_muted)
                                        .child("Working\u{2026}"),
                                )
                            } else {
                                row.child(
                                    button(("trash-restore", index), "Restore")
                                        .child("Restore")
                                        .on_click(restore),
                                )
                                .child(
                                    button(("trash-delete", index), DELETE_LABEL)
                                        .child(icon("delete", 16.0, theme.error_text))
                                        .on_click(ask),
                                )
                            }
                        })
                });
                div()
                    .id("trash-browser-list")
                    .role(Role::List)
                    .aria_label("Trash")
                    .max_h(px(LIST_HEIGHT))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(theme::space(1)))
                    .py(px(theme::space(1)))
                    .children(rows)
                    .into_any_element()
            }
        };
        let error = browser.error.clone().map(|error| {
            div()
                .text_size(px(11.0))
                .text_color(theme.error_text)
                .child(error)
                .into_any_element()
        });
        let done: overlays::Chosen = Box::new(cx.listener(|this, _, _, cx| {
            this.stop_trash_browser(cx);
        }));
        let message = format!(
            "Restored items go back to their original folder \u{2014} {}-day auto-purge \
             applies here (not to your system trash).",
            maple_trash::DAYS_KEPT
        );
        Some(
            overlays::sheet(
                format!("Trash \u{2014} {}", name_of(&browser.root)).into(),
                message.into(),
                error
                    .into_iter()
                    .chain([content, overlays::sheet_button("Done", theme, done)])
                    .collect(),
                theme,
                window,
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(original: &str, day: Option<&str>) -> Trashed {
        Trashed {
            path: PathBuf::from("/photos/.maple/trash").join(original),
            original: PathBuf::from(original),
            day: day.and_then(Day::parse),
        }
    }

    #[test]
    fn a_row_says_where_the_photo_was_and_when_it_went() {
        assert_eq!(
            detail(&item("2025/Maui/IMG_1.dng", Some("2026-12-17"))),
            "2025/Maui \u{b7} Trashed Dec 17, 2026"
        );
        assert_eq!(
            detail(&item("IMG_1.dng", Some("2026-12-17"))),
            "Trashed Dec 17, 2026"
        );
        assert_eq!(detail(&item("Album/IMG_1.dng", None)), "Album");
        assert_eq!(detail(&item("IMG_1.dng", None)), "");
    }

    #[test]
    fn a_failure_names_the_photo_and_what_was_tried() {
        let photo = item("Album/IMG_1.dng", None);
        assert_eq!(
            failure(Change::Restore, &photo, "no room"),
            "Couldn't restore \u{201c}IMG_1.dng\u{201d}: no room"
        );
        assert_eq!(
            failure(Change::Delete, &photo, "locked"),
            "Couldn't permanently delete \u{201c}IMG_1.dng\u{201d}: locked"
        );
    }
}
