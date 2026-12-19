//! The Settings sheet, with the sections the WinUI app's Settings window had and this app
//! can honour: the library folders and whether each answers, the two interface switches
//! the Mac and Windows apps share, what the caches hold and where the files are, and About.
use std::path::{Path, PathBuf};

use gpui::{div, prelude::*, px, AnyElement, Context, SharedString, Task, Window};

use crate::{
    app::{Browser, Mode},
    diag, info, overlays,
    settings::{cache_folder, thumbnail_cache, Settings},
    theme::Theme,
};

const TITLE: &str = "Maple Settings";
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
    reachable: Vec<bool>,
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

fn shown(path: Option<PathBuf>) -> SharedString {
    path.map_or_else(
        || "Not available on this device".into(),
        |path| path.display().to_string().into(),
    )
}

fn heading(title: &'static str, theme: &Theme) -> AnyElement {
    div()
        .pt(px(8.0))
        .text_size(px(11.0))
        .text_color(theme.ink_muted)
        .child(title)
        .into_any_element()
}

fn row(
    label: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    theme: &Theme,
) -> gpui::Div {
    let label: SharedString = label.into();
    let detail: SharedString = detail.into();
    div().flex().flex_row().items_center().gap(px(12.0)).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(div().text_size(px(13.0)).child(label))
            .when(!detail.is_empty(), |text| {
                text.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.ink_muted)
                        .child(detail),
                )
            }),
    )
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
                reachable: roots.iter().map(|root| root.is_dir()).collect(),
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
        if self.stack_pairs == stack {
            return;
        }
        self.stack_pairs = stack;
        self.save_setting(|settings| settings.stack_raw_jpeg = Some(stack));
        self.grid_menu.arranging.forget_pairs();
        if let Some(folder) = self.folder.clone() {
            self.reload(&folder, window, cx);
        }
        cx.notify();
    }

    fn switch(
        &self,
        name: &'static str,
        on: bool,
        cx: &mut Context<Self>,
        set: impl Fn(&mut Self, bool, &mut Window, &mut Context<Self>) + Clone + 'static,
    ) -> gpui::Div {
        let choice = |label: &'static str, value: bool| {
            let set = set.clone();
            overlays::chip(label, on == value, &self.theme)
                .id((name, usize::from(value)))
                .aria_label(format!("{name}: {label}"))
                .on_click(cx.listener(move |this, _, window, cx| set(this, value, window, cx)))
        };
        div()
            .flex()
            .flex_row()
            .gap(px(4.0))
            .child(choice("On", true))
            .child(choice("Off", false))
    }

    pub(crate) fn preferences_sheet(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let preferences = self.grid_menu.preferences.as_ref()?;
        let theme = &self.theme;
        let measured = preferences.measured.as_ref();
        let roots = self.tree.roots();
        let folders = roots.iter().enumerate().map(|(index, root)| {
            let state = match measured.and_then(|measured| measured.reachable.get(index)) {
                None => "Checking availability\u{2026}",
                Some(true) => "Available",
                Some(false) => "Not currently reachable",
            };
            row(root.display().to_string(), state, theme).into_any_element()
        });
        let no_folders = roots.is_empty().then(|| {
            row(
                "No library folders yet",
                "Add a folder from the sidebar's + button, or File, Open Folder\u{2026}.",
                theme,
            )
            .into_any_element()
        });
        let sidebar = row(
            "Show the folders sidebar",
            "The choice is kept across launches.",
            theme,
        )
        .child(self.switch(
            "Show the folders sidebar",
            self.sidebar_visible,
            cx,
            |this, on, _, cx| {
                if this.sidebar_visible != on {
                    this.toggle_sidebar(cx);
                }
            },
        ));
        let pairs = row(
            "Show one image for RAW+JPEG pairs",
            "A RAW and a JPEG with the same name in one folder show as one image, the RAW. \
             Turn off to show both files as separate images.",
            theme,
        )
        .child(self.switch(
            "Show one image for RAW+JPEG pairs",
            self.stack_pairs,
            cx,
            Self::show_pairs_as_one,
        ));
        let thumbnails = measured.map_or_else(
            || "Measuring\u{2026}".to_owned(),
            |measured| info::file_size(measured.thumbnails),
        );
        let done = overlays::sheet_button(
            "Done",
            theme,
            Box::new(cx.listener(|this, _, _, cx| {
                this.stop_preferences(cx);
            })),
        );
        let rows = std::iter::once(heading("LIBRARY FOLDERS", theme))
            .chain(folders)
            .chain(no_folders)
            .chain([
                heading("INTERFACE", theme),
                sidebar.into_any_element(),
                pairs.into_any_element(),
                heading("STORAGE & DIAGNOSTICS", theme),
                row(
                    format!("Thumbnail cache \u{b7} {thumbnails}"),
                    shown(thumbnail_cache()),
                    theme,
                )
                .into_any_element(),
                row(
                    "Diagnostics log",
                    shown(cache_folder().map(|folder| folder.join("maple.log"))),
                    theme,
                )
                .into_any_element(),
                row(
                    "Settings file",
                    shown(
                        self.settings
                            .as_ref()
                            .map(|settings| settings.path().to_path_buf()),
                    ),
                    theme,
                )
                .into_any_element(),
                heading("ABOUT", theme),
                row("Maple", format!("Version {VERSION}"), theme).into_any_element(),
                done,
            ])
            .collect();
        Some(overlays::sheet(TITLE.into(), "".into(), rows, theme, window).into_any_element())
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
