//! The folder tiles the Transit browse design shows above the photos: one per subfolder,
//! 180 × 64 at the grid's margin, each with how many photos it holds; a click opens it.
//! Hidden in multi-select mode.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui::{
    accesskit::Role, div, prelude::*, px, relative, AnyElement, Context, SharedString, Task,
};

use crate::{app::Browser, folders, icons::icon, library, photo_moving::DraggedPhoto};

/// How many photos each subfolder holds of its own, counted off the UI thread.
#[derive(Default)]
pub(crate) struct Counts {
    photos: HashMap<PathBuf, usize>,
    _task: Option<Task<()>>,
}

pub(crate) fn count_label(photos: usize) -> String {
    match photos {
        0 => "Empty".to_owned(),
        1 => "1 photo".to_owned(),
        many => format!("{many} photos"),
    }
}

const TILE_WIDTH: f32 = 180.0;
const TILE_HEIGHT: f32 = 64.0;
const GAP: f32 = 4.0;
const PADDING: f32 = crate::title_row::MARGIN;

impl Browser {
    /// Lists `folder`'s subfolders again for its tiles and counts what each holds.
    pub(crate) fn refresh_subfolders(&mut self, folder: &Path, cx: &mut Context<Self>) {
        self.subfolders = folders::subfolders(folder);
        let (listed, pairs_as_one) = (self.subfolders.clone(), self.stack_pairs);
        let counted = cx.background_executor().spawn(async move {
            listed
                .into_iter()
                .filter_map(|folder| {
                    let photos = library::listing(&folder, pairs_as_one).ok()?.len();
                    Some((folder, photos))
                })
                .collect::<HashMap<_, _>>()
        });
        self.subfolder_counts._task = Some(cx.spawn(async move |this, cx| {
            let photos = counted.await;
            let _ = this.update(cx, |this, cx| {
                this.subfolder_counts.photos = photos;
                cx.notify();
            });
        }));
    }

    pub(crate) fn folder_tiles(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.select_mode || self.subfolders.is_empty() {
            return None;
        }
        let theme = &self.theme;
        let value = crate::theme::type_role("value");
        let tiles = self.subfolders.iter().map(|folder| {
            let name = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let count = self
                .subfolder_counts
                .photos
                .get(folder)
                .map(|n| count_label(*n));
            let path = folder.clone();
            let drop_fill = theme.selected;
            div()
                .id(SharedString::from(format!(
                    "subfolder:{}",
                    folder.display()
                )))
                .role(Role::Button)
                .aria_label(name.clone())
                .w(px(TILE_WIDTH))
                .h(px(TILE_HEIGHT))
                .px(px(14.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .rounded(px(2.0))
                .bg(theme.raised)
                .cursor_pointer()
                .active(|tile| tile.bg(theme.selected))
                .on_click(cx.listener(move |this, _, window, cx| this.open(&path, window, cx)))
                .drag_over::<DraggedPhoto>(move |tile, _, _, _| tile.bg(drop_fill))
                .on_drop({
                    let path = folder.clone();
                    cx.listener(move |this, dragged: &DraggedPhoto, window, cx| {
                        this.drop_photos(dragged, &path, window, cx)
                    })
                })
                .child(icon("folder", 20.0, theme.marker))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(f32::from(crate::theme::type_role("callout").size)))
                                .child(name),
                        )
                        .children(count.map(|count| {
                            div()
                                .font_family(value.family)
                                .text_size(px(f32::from(value.size)))
                                .text_color(theme.ink_muted)
                                .child(count)
                        })),
                )
        });
        Some(
            div()
                .id("folder-tiles")
                .flex()
                .flex_wrap()
                .flex_none()
                // A folder with many subfolders scrolls them here rather than pushing the
                // photos out of the window. The Mac scrolls both together; the grid's
                // uniform rows can't hold these tiles yet.
                .max_h(relative(0.5))
                .overflow_y_scroll()
                .gap(px(GAP))
                .px(px(PADDING))
                .pt(px(crate::theme::space(3)))
                .bg(theme.base)
                .children(tiles)
                .into_any_element(),
        )
    }
}
