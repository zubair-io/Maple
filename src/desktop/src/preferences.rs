//! Settings: the folders in the library, with a way to add and remove them, the choices
//! that are the app's rather than a folder's, and About.
//! It reads top to bottom on one sheet, which scrolls when the window is short.
use std::{collections::HashSet, path::PathBuf};

use gpui::{
    accesskit::{Role, Toggled},
    div,
    prelude::*,
    px, AnyElement, Context, FontWeight, SharedString, Task, Window,
};

use crate::{
    app::{Browser, Mode},
    chrome::eyebrow,
    diag,
    folder_menu::name_of,
    icons::icon,
    overlays,
    settings::Settings,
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
    /// None while the folders are being asked.
    unreachable: Option<HashSet<PathBuf>>,
    _asking: Task<()>,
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
        let asking = cx.background_executor().spawn(async move {
            roots
                .into_iter()
                .filter(|root| !root.is_dir())
                .collect::<HashSet<PathBuf>>()
        });
        let asking = cx.spawn(async move |this, cx| {
            let unreachable = asking.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(preferences) = this.grid_menu.preferences.as_mut() {
                    preferences.unreachable = Some(unreachable);
                    cx.notify();
                }
            });
        });
        self.grid_menu.preferences = Some(Preferences {
            unreachable: None,
            _asking: asking,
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

    fn folders_group(
        &self,
        unreachable: Option<&HashSet<PathBuf>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let folders = self.tree.roots().iter().map(|root| {
            let name = name_of(root);
            let missing = unreachable.is_some_and(|unreachable| unreachable.contains(root));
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

    pub(crate) fn preferences_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let unreachable = self.grid_menu.preferences.as_ref()?.unreachable.as_ref();
        let theme = &self.theme;
        let version = row()
            .child(text("Maple", None, theme))
            .child(quiet(format!("Version {VERSION}"), theme))
            .into_any_element();
        let groups = vec![
            self.folders_group(unreachable, cx),
            self.photos_group(cx),
            group("About", vec![version], theme),
        ];
        let browser = cx.entity().downgrade();
        let close = move |_: &mut Window, cx: &mut gpui::App| {
            let _ = browser.update(cx, |this, cx| this.stop_preferences(cx));
        };
        Some(overlays::page(TITLE, groups, theme, window, close).into_any_element())
    }
}
