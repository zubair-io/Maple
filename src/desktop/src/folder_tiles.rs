//! The folder tiles the Airport browse design shows above the photos: one per subfolder,
//! 180 × 64 at the grid's margin, a click opens it. Hidden in multi-select mode.
use gpui::{accesskit::Role, div, prelude::*, px, relative, AnyElement, Context, SharedString};

use crate::{app::Browser, icons::icon, photo_moving::DraggedPhoto};

const TILE_WIDTH: f32 = 180.0;
const TILE_HEIGHT: f32 = 64.0;
const GAP: f32 = 4.0;
const PADDING: f32 = crate::title_row::MARGIN;

impl Browser {
    pub(crate) fn folder_tiles(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.select_mode || self.subfolders.is_empty() {
            return None;
        }
        let theme = &self.theme;
        let tiles = self.subfolders.iter().map(|folder| {
            let name = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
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
                        .truncate()
                        .text_size(px(f32::from(crate::theme::type_role("callout").size)))
                        .child(name),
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
