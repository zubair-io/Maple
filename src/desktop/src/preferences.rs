//! Settings: the folders in the library, with a way to add and remove them, the choices
//! that are the app's rather than a folder's, what Maple keeps on this device, and About.
//! It reads top to bottom on one sheet, which scrolls when the window is short.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui::{
    accesskit::{Role, Toggled},
    div,
    prelude::*,
    px, AnyElement, Context, FontWeight, SharedString, Task, Window,
};

use crate::{
    app::{Browser, Mode},
    chrome::eyebrow,
    diag, finder,
    folder_menu::name_of,
    icons::icon,
    info, overlays,
    settings::{cache_folder, thumbnail_cache, Settings},
    theme::{self, Theme},
};

const TITLE: &str = "Settings";
const KEPT: &str =
    "Remove only takes a folder off this list. The folder and its photos stay on your computer.";
const PAIRS: &str = "Show one image for RAW+JPEG pairs";
const VERSION: &str = match option_env!("MAPLE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

pub(crate) struct Preferences {
    /// None while the folders are being asked and the cache is being measured.
    measured: Option<Measured>,
    _measuring: Task<()>,
}

struct Measured {
    unreachable: HashSet<PathBuf>,
    thumbnails: u64,
}

/// What a folder holds, links and unreadable entries left out.
fn folder_size(folder: &Path) -> u64 {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?)))
        .map(|(path, entry)| {
            if entry.is_dir() {
                folder_size(&path)
            } else if entry.is_file() {
                entry.len()
            } else {
                0
            }
        })
        .sum()
}

/// A titled group: its rows on one raised card, divided by hairlines.
fn group(title: &'static str, rows: Vec<AnyElement>, theme: &Theme) -> AnyElement {
    let caps = theme::type_role("caps");
    let line = theme.line;
    div()
        .id(title)
        .role(Role::Group)
        .aria_label(title)
        .flex()
        .flex_col()
        .gap(px(theme::space(1)))
        .child(
            div()
                .px(px(theme::space(3)))
                .text_size(px(f32::from(caps.size)))
                .font_weight(FontWeight::BLACK)
                .text_color(theme.ink_muted)
                .child(eyebrow(title)),
        )
        .child(
            div()
                .rounded(px(theme::radius("control")))
                .bg(theme.float)
                .overflow_hidden()
                .children(rows.into_iter().enumerate().map(|(position, row)| {
                    div()
                        .when(position > 0, |row| row.border_t_1().border_color(line))
                        .child(row)
                })),
        )
        .into_any_element()
}

fn row() -> gpui::Div {
    div()
        .min_h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
        .px(px(theme::space(3)))
        .py(px(theme::space(1)))
        .flex()
        .items_center()
        .gap(px(theme::space(2)))
}

/// What a row is about, with a quieter line under it when it needs one.
fn text(label: impl Into<SharedString>, detail: Option<AnyElement>, theme: &Theme) -> gpui::Div {
    let label: SharedString = label.into();
    let callout = theme::type_role("callout");
    let caption = theme::type_role("caption");
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .truncate()
                .text_size(px(f32::from(callout.size)))
                .line_height(px(f32::from(callout.line_height)))
                .child(label),
        )
        .children(detail.map(|detail| {
            div()
                .text_size(px(f32::from(caption.size)))
                .line_height(px(f32::from(caption.line_height)))
                .text_color(theme.ink_muted)
                .child(detail)
        }))
}

fn quiet(value: impl Into<SharedString>, theme: &Theme) -> gpui::Div {
    let value: SharedString = value.into();
    div()
        .flex_none()
        .text_size(px(f32::from(theme::type_role("caption").size)))
        .text_color(theme.ink_muted)
        .child(value)
}

impl Browser {
    pub(crate) fn save_setting(&self, change: impl FnOnce(&mut Settings)) {
        let Some(settings) = self.settings.as_ref() else {
            return;
        };
        if let Err(error) = settings.update(change) {
            diag::log(format!("settings: {error}"));
        }
    }

    pub(crate) fn show_preferences(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Edit || self.grid_menu.asking() {
            return;
        }
        self.close_menus();
        self.show(Mode::Browse, cx);
        let roots = self.tree.roots().to_vec();
        let measuring = cx.background_executor().spawn(async move {
            Measured {
                unreachable: roots.into_iter().filter(|root| !root.is_dir()).collect(),
                thumbnails: thumbnail_cache().map_or(0, |cache| folder_size(&cache)),
            }
        });
        let measuring = cx.spawn(async move |this, cx| {
            let measured = measuring.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(preferences) = this.grid_menu.preferences.as_mut() {
                    preferences.measured = Some(measured);
                    cx.notify();
                }
            });
        });
        self.grid_menu.preferences = Some(Preferences {
            measured: None,
            _measuring: measuring,
        });
        cx.notify();
    }

    pub(crate) fn stop_preferences(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.grid_menu.preferences.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    fn show_pairs_as_one(&mut self, stack: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.stack_pairs = stack;
        self.save_setting(|settings| settings.stack_raw_jpeg = Some(stack));
        self.grid_menu.arranging.forget_pairs();
        if let Some(folder) = self.folder.clone() {
            self.reload(&folder, window, cx);
        }
        cx.notify();
    }

    fn folders_group(&self, measured: Option<&Measured>, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let folders = self.tree.roots().iter().map(|root| {
            let name = name_of(root);
            let missing = measured.is_some_and(|measured| measured.unreachable.contains(root));
            let path = div()
                .truncate()
                .text_ellipsis_middle()
                .child(root.display().to_string())
                .into_any_element();
            let remove = format!("Remove {name} from Maple");
            let folder = root.clone();
            row()
                .child(icon("folder", 20.0, theme.ink_muted))
                .child(text(name, Some(path), theme))
                .when(missing, |row| {
                    row.child(quiet("Can't be reached", theme).text_color(theme.changed))
                })
                .child(
                    overlays::text_button(
                        SharedString::from(format!("remove:{}", root.display())),
                        "Remove",
                        theme,
                    )
                    .mr(px(-theme::space(1)))
                    .aria_label(remove)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.remove_from_list(&folder, window, cx)
                    })),
                )
                .into_any_element()
        });
        let hover = theme::ui_token("surface_hover");
        let add = row()
            .id("settings-add-folder")
            .role(Role::Button)
            .aria_label(crate::sidebar::ADD_FOLDER)
            .cursor_pointer()
            .hover(move |row| row.bg(hover))
            .on_click(cx.listener(|this, _, window, cx| this.prompt_to_add_folder(window, cx)))
            .child(icon("add", 20.0, theme.ink_muted))
            .child(text(crate::sidebar::ADD_FOLDER, None, theme))
            .into_any_element();
        let rows = folders.chain([add]).collect();
        let note = quiet(KEPT, theme).id("settings-folders-note");
        div()
            .flex()
            .flex_col()
            .gap(px(theme::space(1)))
            .child(group("Folders", rows, theme))
            .child(note.px(px(theme::space(3))))
            .into_any_element()
    }

    fn photos_group(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let on = self.stack_pairs;
        let detail = "Off shows the RAW and its JPEG as separate images.".into_any_element();
        let pairs = row()
            .id("settings-pairs")
            .role(Role::Switch)
            .aria_label(PAIRS)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_pairs_as_one(!this.stack_pairs, window, cx)
            }))
            .child(text(PAIRS, Some(detail), theme))
            .child(overlays::switch(on, theme))
            .into_any_element();
        group("Photos", vec![pairs], theme)
    }

    fn storage_group(&self, measured: Option<&Measured>, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let kept = |id: &'static str, label: &'static str, value: String, path: Option<PathBuf>| {
            let show = path.map(|path| {
                overlays::text_button(id, finder::REVEAL_LABEL, theme)
                    .mr(px(-theme::space(1)))
                    .aria_label(format!("{label}: {}", finder::REVEAL_LABEL))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        finder::reveal(std::slice::from_ref(&path), cx)
                    }))
            });
            row()
                .child(text(label, None, theme))
                .child(quiet(value, theme))
                .children(show)
                .into_any_element()
        };
        let thumbnails = measured.map_or_else(
            || "Measuring\u{2026}".to_owned(),
            |measured| info::file_size(measured.thumbnails),
        );
        let log = cache_folder().map(|folder| folder.join("maple.log"));
        let settings = self
            .settings
            .as_ref()
            .map(|settings| settings.path().to_path_buf());
        let rows = vec![
            kept(
                "show-thumbnails",
                "Thumbnails",
                thumbnails,
                thumbnail_cache(),
            ),
            kept("show-log", "Diagnostics log", String::new(), log),
            kept("show-settings", "Settings file", String::new(), settings),
        ];
        group("On this device", rows, theme)
    }

    pub(crate) fn preferences_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let measured = self.grid_menu.preferences.as_ref()?.measured.as_ref();
        let theme = &self.theme;
        let version = row()
            .child(text("Maple", None, theme))
            .child(quiet(format!("Version {VERSION}"), theme))
            .into_any_element();
        let groups = vec![
            self.folders_group(measured, cx),
            self.photos_group(cx),
            self.storage_group(measured, cx),
            group("About", vec![version], theme),
        ];
        let browser = cx.entity().downgrade();
        let close = move |_: &mut Window, cx: &mut gpui::App| {
            let _ = browser.update(cx, |this, cx| this.stop_preferences(cx));
        };
        Some(overlays::page(TITLE, groups, theme, window, close).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_measures_its_files_at_every_depth() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("a/b")).unwrap();
        std::fs::write(folder.path().join("one"), [0u8; 10]).unwrap();
        std::fs::write(folder.path().join("a/b/two"), [0u8; 32]).unwrap();
        assert_eq!(folder_size(folder.path()), 42);
        assert_eq!(folder_size(&folder.path().join("missing")), 0);
    }
}
