//! The sidebar as the Apple app draws it on the Mac (LibrarySidebar, MuiTreeRow): a
//! FOLDERS section of the folders the user added, each opening onto its subfolders. Like
//! the Mac, it draws nothing until a folder has been opened. The Mac's Photos Library
//! section has no counterpart: PhotoKit is Apple-only.
use std::path::{Path, PathBuf};

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, PathPromptOptions, SharedString,
    Window,
};

use crate::{
    app::Browser,
    chrome::{circle_button, eyebrow, TOP_BAR_HEIGHT},
    folders::{self, Row},
    icons::icon,
    photo_moving::DraggedPhoto,
};

pub const SIDEBAR_WIDTH: f32 = 220.0;
const SECTION_HEADER_HEIGHT: f32 = 30.0;
const ROW_HEIGHT: f32 = 44.0;
const ROW_INDENT: f32 = 16.0;
const SELECTED_BAR: f32 = 2.0;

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
            .child(
                div()
                    .h(px(TOP_BAR_HEIGHT))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_end()
                    .px(px(8.0))
                    .window_control_area(gpui::WindowControlArea::Drag)
                    .child(circle_button(
                        "sidebar-toggle",
                        "dock_to_left",
                        "Hide sidebar",
                        theme,
                        cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)),
                    )),
            )
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py(px(4.0))
                    .when(has_folders, |list| {
                        list.child(self.section_header(cx))
                            .when(self.tree.section_open, |list| {
                                list.children(
                                    self.tree
                                        .rows()
                                        .into_iter()
                                        .map(|row| self.folder_row(row, cx)),
                                )
                            })
                            .child(div().my(px(4.0)).h(px(0.5)).bg(theme.line))
                    }),
            )
    }

    fn section_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let open = self.tree.section_open;
        div()
            .id("folders-header")
            .role(Role::Button)
            .aria_label("Folders")
            .aria_expanded(open)
            .h(px(SECTION_HEADER_HEIGHT))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.tree.section_open = !this.tree.section_open;
                cx.notify();
            }))
            .child(icon(
                if open { "expand_more" } else { "chevron_right" },
                14.0,
                theme.ink_muted,
            ))
            .child(
                div()
                    .flex_1()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.ink_muted)
                    .child(eyebrow("Folders")),
            )
            .child(
                div()
                    .id("add-folder")
                    .role(Role::Button)
                    .aria_label("Add folder")
                    .size(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.prompt_to_add_folder(window, cx)
                    }))
                    .child(icon("add", 14.0, theme.ink_muted)),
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
            .relative()
            .min_h(px(ROW_HEIGHT))
            .py(px(8.0))
            .pl(px(16.0 + row.depth as f32 * ROW_INDENT))
            .pr(px(16.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .when(selected, |row| {
                row.bg(theme.float).child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(SELECTED_BAR))
                        .bg(theme.marker),
                )
            })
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
            .child(chevron.unwrap_or_else(|| div().w(px(16.0)).flex_none().into_any_element()))
            .child(icon("folder", 16.0, theme.ink_muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0))
                    .child(row.name),
            )
            .into_any_element()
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
