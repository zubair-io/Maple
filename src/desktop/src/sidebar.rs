//! The sidebar of the Transit browse design: a PHOTOS heading over the folders the user
//! added, each opening onto its subfolders, the open folder as a filled rounded row, and
//! under the list, always in view, Add Folder, Open Photo and Settings. The design's Timeline, Maps and Photo Library
//! rows have nothing behind them on this platform, so they are not drawn.
use std::path::{Path, PathBuf};

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, PathPromptOptions, SharedString,
    Window,
};
use transit_gpui::scroll_area;

use crate::{
    app::Browser,
    chrome::eyebrow,
    folders::{self, Row},
    icons::icon,
    photo_moving::DraggedPhoto,
};

pub const SIDEBAR_WIDTH: f32 = 320.0;
/// Below this window width the folder tree hides (Transit 5.4).
const SIDEBAR_BREAKPOINT: f32 = 760.0;
const ROW_HEIGHT: f32 = 32.0;
const FOOT_ROW_HEIGHT: f32 = 36.0;
const ROW_INDENT: f32 = 16.0;
const INSET: f32 = 12.0;
pub(crate) const ADD_FOLDER: &str = "Add Folder\u{2026}";
pub(crate) const OPEN_PHOTO: &str = "Open Photo\u{2026}";

/// A window below the design's narrow breakpoint: no folder tree, and the title on a
/// line of its own.
pub(crate) fn narrow(window: &Window) -> bool {
    f32::from(window.viewport_size().width) < SIDEBAR_BREAKPOINT
}

impl Browser {
    pub(crate) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let has_folders = !self.tree.roots().is_empty();
        div()
            .id("sidebar")
            .role(Role::Navigation)
            .aria_label("Library")
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(theme.side)
            .border_r_1()
            .border_color(theme.line)
            .child(
                div()
                    .h(px(crate::title_row::CAPTION_HEIGHT / 2.0
                        + crate::title_row::TRAFFIC_LIGHTS_CLEARANCE))
                    .flex_none()
                    .window_control_area(gpui::WindowControlArea::Drag),
            )
            .child(scroll_area(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .px(px(INSET))
                    .child(self.section_header(cx))
                    .when(has_folders && self.tree.section_open, |list| {
                        list.children(
                            self.tree
                                .rows()
                                .into_iter()
                                .map(|row| self.folder_row(row, cx)),
                        )
                    }),
            ))
            .child(self.sidebar_foot(cx))
    }

    fn heading(
        &self,
        id: &'static str,
        glyph: &'static str,
        title: &'static str,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = &self.theme;
        let caps = crate::theme::type_role("caps");
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(title)
            .h(px(ROW_HEIGHT))
            .px(px(INSET))
            .flex()
            .items_center()
            .gap(px(crate::theme::space(1)))
            .cursor_pointer()
            .child(icon(glyph, 14.0, theme.ink_muted))
            .child(
                div()
                    .flex_1()
                    .text_size(px(f32::from(caps.size)))
                    .font_weight(gpui::FontWeight::BLACK)
                    .text_color(theme.ink_muted)
                    .child(eyebrow(title)),
            )
    }

    fn section_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        self.heading("folders-header", "photo", "Photos")
            .aria_expanded(self.tree.section_open)
            .on_click(cx.listener(|this, _, _, cx| {
                this.tree.section_open = !this.tree.section_open;
                cx.notify();
            }))
    }

    /// Outside the scrolling list, so a long folder tree never pushes these out of view.
    fn sidebar_foot(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let hover = theme.raised;
        let item = |id: &'static str, glyph: &'static str, label: &'static str| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .h(px(FOOT_ROW_HEIGHT))
                .px(px(INSET))
                .flex()
                .items_center()
                .gap(px(crate::theme::space(1)))
                .rounded(px(crate::theme::radius("control")))
                .cursor_pointer()
                .hover(move |row| row.bg(hover))
                .text_size(px(f32::from(crate::theme::type_role("callout").size)))
                .child(icon(glyph, 16.0, theme.ink_muted))
                .child(label)
        };
        div()
            .flex_none()
            .p(px(INSET))
            .border_t_1()
            .border_color(theme.line)
            .child(
                item("sidebar-add-folder", "add", ADD_FOLDER).on_click(
                    cx.listener(|this, _, window, cx| this.prompt_to_add_folder(window, cx)),
                ),
            )
            .child(
                item("sidebar-open-photo", "photo", OPEN_PHOTO).on_click(
                    cx.listener(|this, _, window, cx| this.prompt_to_open_photo(window, cx)),
                ),
            )
            .child(
                item("sidebar-settings", "tune", "Settings")
                    .on_click(cx.listener(|this, _, _, cx| this.show_preferences(cx))),
            )
    }

    fn folder_row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let selected = self.folder.as_deref() == Some(row.path.as_path());
        let chevron = row.may_have_children.then(|| {
            let path = row.path.clone();
            div()
                .id(SharedString::from(format!(
                    "chevron:{}",
                    row.path.display()
                )))
                .role(Role::Button)
                .aria_label(if row.expanded { "Collapse" } else { "Expand" })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_folder(&path, cx)
                }))
                .child(icon(
                    if row.expanded {
                        "expand_more"
                    } else {
                        "chevron_right"
                    },
                    16.0,
                    theme.ink_muted,
                ))
                .into_any_element()
        });
        let path = row.path.clone();
        let drop_fill = theme.selected;
        div()
            .id(SharedString::from(format!("folder:{}", row.path.display())))
            .role(Role::TreeItem)
            .aria_label(row.name.clone())
            .aria_selected(selected)
            .aria_expanded(row.expanded)
            .min_h(px(ROW_HEIGHT))
            .pl(px(INSET + (row.depth + 1) as f32 * ROW_INDENT))
            .pr(px(INSET))
            .flex()
            .items_center()
            .gap(px(crate::theme::space(1)))
            .rounded(px(crate::theme::radius("control")))
            .cursor_pointer()
            .when(selected, |row| row.bg(theme.selected))
            .on_mouse_down(gpui::MouseButton::Right, {
                let path = row.path.clone();
                cx.listener(move |this, event, _, cx| this.open_folder_menu(&path, event, cx))
            })
            .drag_over::<DraggedPhoto>(move |row, _, _, _| row.bg(drop_fill))
            .on_drop({
                let path = row.path.clone();
                cx.listener(move |this, dragged: &DraggedPhoto, window, cx| {
                    this.drop_photos(dragged, &path, window, cx)
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(listing) = this.tree.expand(&path) {
                    this.list_folders(vec![listing], cx);
                }
                this.open(&path, window, cx);
            }))
            .child(icon("folder", 16.0, theme.ink_muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(f32::from(crate::theme::type_role("callout").size)))
                    .when(selected, |name| name.font_weight(gpui::FontWeight::BOLD))
                    .child(row.name),
            )
            .children(chevron)
            .into_any_element()
    }

    /// The sidebar steps aside for the Inspect panel, and below the design's
    /// narrow breakpoint, where the folder tree would crowd the photos off screen.
    pub(crate) fn sidebar_shown(&self, window: &Window) -> bool {
        self.sidebar_visible
            && self.mode == crate::app::Mode::Browse
            && !self.inspecting()
            && !narrow(window)
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let visible = !self.sidebar_visible;
        self.sidebar_visible = visible;
        self.save_setting(|settings| settings.sidebar_visible = Some(visible));
        cx.notify();
    }

    fn toggle_folder(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.tree.is_expanded(path) {
            self.tree.collapse(path);
        } else if let Some(listing) = self.tree.expand(path) {
            self.list_folders(vec![listing], cx);
        }
        cx.notify();
    }

    /// Lists subfolders off the UI thread: a network share can take a while to answer.
    pub(crate) fn list_folders(&mut self, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        if folders.is_empty() {
            return;
        }
        let listed = cx.background_executor().spawn(async move {
            folders
                .into_iter()
                .map(|folder| {
                    let children = folders::subfolders(&folder);
                    (folder, children)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let listed = listed.await;
            let _ = this.update(cx, |this, cx| {
                for (folder, children) in listed {
                    this.tree.listed(folder, children);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn prompt_to_add_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Add".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            if let Some(folder) = paths.into_iter().next() {
                let _ = this.update_in(cx, |this, window, cx| this.pick(&folder, window, cx));
            }
        })
        .detach();
    }

    pub(crate) fn prompt_to_open_photo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            if let Some(photo) = paths.into_iter().next() {
                let _ = this.update_in(cx, |this, window, cx| {
                    if crate::library::media_kind(&photo).is_some() {
                        this.open_photo(&photo, window, cx);
                    } else {
                        // The system's picker can't be told which files are photos.
                        let name = crate::folder_menu::name_of(&photo);
                        this.error = Some(format!("Maple can't open {name}.").into());
                        this.retry = None;
                        // Only Browse shows the banner.
                        if this.mode == crate::app::Mode::Preview {
                            this.show(crate::app::Mode::Browse, cx);
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// A folder chosen in the picker is saved as a top-level folder, as the Mac saves
    /// every folder the user picks, even one inside another.
    pub(crate) fn pick(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.tree.add_root(folder) {
            self.save_roots();
        }
        self.open(folder, window, cx);
    }

    /// Makes `folder` reachable in the tree: added as a top-level folder when it is
    /// outside every saved one, and its ancestors opened.
    pub(crate) fn show_in_tree(&mut self, folder: &Path, cx: &mut Context<Self>) {
        if !self.tree.holds(folder) && self.tree.add_root(folder) {
            self.save_roots();
        }
        let listings = self.tree.reveal(folder);
        self.list_folders(listings, cx);
    }
}

#[cfg(test)]
mod tests {
    use crate::folders::FolderTree;
    use std::path::PathBuf;

    #[test]
    fn a_new_tree_shows_its_folders_section_open() {
        let tree = FolderTree::with_roots(vec![PathBuf::from("/photos")]);
        assert!(tree.section_open);
    }
}
