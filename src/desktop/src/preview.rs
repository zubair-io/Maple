//! Preview, laid out as the Mac's `PreviewView` on a wide window: the photo fit edge to
//! edge, a floating header (back, the file name, Photo information), the navigation rail
//! on the left (thumbnails or a named list), and the info inspector on the right.
use std::ops::Range;

use gpui::{
    accesskit::Role, div, img, prelude::*, px, uniform_list, AnyElement, ClickEvent, Context,
    FontWeight, ImageSource, ObjectFit, Window,
};

use crate::{
    app::{free, Browser, Mode, Preview},
    culling,
    icons::icon,
    tiles::Tile,
};

const HEADER_MAX_WIDTH: f32 = 600.0;
const HEADER_HEIGHT: f32 = 44.0;
const HEADER_ICON: f32 = 22.0;
const RAIL_INSET: f32 = 12.0;
const RAIL_PADDING: f32 = 6.0;
const RAIL_MAX_HEIGHT: f32 = 480.0;
const RAIL_TOGGLE_HEIGHT: f32 = 44.0;
const THUMB: (f32, f32) = (90.0, 60.0);
const THUMB_GAP: f32 = 6.0;
const ROW_THUMB: (f32, f32) = (56.0, 44.0);
const ROW_HEIGHT: f32 = 52.0;
const ROW_GAP: f32 = 2.0;

pub fn rail_width(list: bool) -> f32 {
    if list {
        224.0
    } else {
        106.0
    }
}

/// The list's own height: every item, up to the panel's cap less its toggle and padding.
pub fn rail_list_height(list: bool, count: usize) -> f32 {
    let item = if list {
        ROW_HEIGHT + ROW_GAP
    } else {
        THUMB.1 + THUMB_GAP
    };
    let cap = RAIL_MAX_HEIGHT - 2.0 * RAIL_PADDING - RAIL_TOGGLE_HEIGHT - RAIL_PADDING;
    (count as f32 * item).min(cap)
}

impl Browser {
    pub(crate) fn show(&mut self, mode: Mode, cx: &mut Context<Self>) {
        let mode = if self.selection.cursor().is_none() {
            Mode::Browse
        } else {
            mode
        };
        if let Some(index) = self.selection.cursor() {
            match mode {
                Mode::Browse => self.scroll_to_photo(index),
                Mode::Preview => self.rail_scroll.scroll_to_item(
                    self.position_of(index).unwrap_or(0),
                    gpui::ScrollStrategy::Center,
                ),
            }
        }
        self.mode = mode;
        cx.notify();
    }

    fn photo(&self) -> AnyElement {
        let theme = &self.theme;
        let caption = |index: usize| {
            self.photos
                .get(index)
                .map(|photo| culling::spoken(&photo.name, self.culling.get(index)))
                .unwrap_or_default()
        };
        let (body, label): (AnyElement, String) = match &self.preview {
            Preview::Empty => (div().into_any_element(), String::new()),
            Preview::Loading(index) => (div().into_any_element(), caption(*index)),
            Preview::Failed(index, error) => (
                div()
                    .text_color(theme.ink_muted)
                    .child(error.clone())
                    .into_any_element(),
                caption(*index),
            ),
            Preview::Ready(index, pixels) => (
                img(ImageSource::Render(pixels.image.clone()))
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                caption(*index),
            ),
        };
        div()
            .id("preview-photo")
            .role(Role::Image)
            .aria_label(label)
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(body)
            .into_any_element()
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let ink = self.theme.ink;
        let glass = |element: gpui::Stateful<gpui::Div>| {
            element
                .h(px(HEADER_HEIGHT))
                .rounded_full()
                .bg(self.theme.plate)
                .border(px(0.5))
                .border_color(self.theme.plate_edge)
                .flex()
                .items_center()
                .justify_center()
        };
        let name = self
            .selection
            .cursor()
            .and_then(|index| self.photos.get(index))
            .map(|photo| photo.name.clone())
            .unwrap_or_default();
        let back = glass(div().id("preview-back"))
            .w(px(HEADER_HEIGHT))
            .flex_none()
            .role(Role::Button)
            .aria_label("Back")
            .cursor_pointer()
            .child(icon("chevron_left", HEADER_ICON, ink))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.show(Mode::Browse, cx)));
        let title = glass(div().id("preview-filename"))
            .flex_1()
            .min_w_0()
            .px(px(12.0))
            .child(
                div()
                    .min_w_0()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink)
                    .whitespace_nowrap()
                    .text_ellipsis_middle()
                    .overflow_hidden()
                    .child(name),
            );
        let info = glass(div().id("preview-info-capsule"))
            .flex_none()
            .px(px(4.0))
            .child(
                div()
                    .id("preview-info")
                    .role(Role::Button)
                    .aria_label("Photo information")
                    .aria_selected(self.info_open)
                    .size(px(HEADER_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(icon("info", HEADER_ICON, ink))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_info(cx))),
            );
        div()
            .absolute()
            .top(px(12.0))
            .left_0()
            .right_0()
            .px(px(20.0))
            .flex()
            .justify_center()
            .child(
                div()
                    .id("preview-header")
                    .role(Role::Toolbar)
                    .w_full()
                    .max_w(px(HEADER_MAX_WIDTH))
                    .flex()
                    .gap(px(12.0))
                    .child(back)
                    .child(title)
                    .child(info),
            )
            .into_any_element()
    }

    fn rail(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let ink = self.theme.ink;
        let list = self.rail_list;
        let count = self.shown.len();
        let (toggle_label, toggle_icon, spoken) = if list {
            ("Filmstrip", "movie", "Show filmstrip")
        } else {
            ("Photo list", "list", "Show photo list")
        };
        let toggle = div()
            .id("preview-navigation-toggle")
            .role(Role::Button)
            .aria_label(spoken)
            .w_full()
            .min_h(px(RAIL_TOGGLE_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .cursor_pointer()
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink)
            .child(icon(toggle_icon, 16.0, ink))
            .child(toggle_label)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.rail_list = !this.rail_list;
                if let Some(position) = this
                    .selection
                    .cursor()
                    .and_then(|index| this.position_of(index))
                {
                    this.rail_scroll
                        .scroll_to_item(position, gpui::ScrollStrategy::Center);
                }
                cx.notify();
            }));
        let items = uniform_list(
            "preview-rail",
            count,
            cx.processor(move |this, range: Range<usize>, window, cx| {
                this.rail_items(range, list, window, cx)
            }),
        )
        .track_scroll(&self.rail_scroll)
        .w_full()
        .h(px(rail_list_height(list, count)));
        div()
            .absolute()
            .left(px(RAIL_INSET))
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .child(
                div()
                    .id("preview-navigation-rail")
                    .role(Role::Navigation)
                    .aria_label(if list { "Photo list" } else { "Filmstrip" })
                    .w(px(rail_width(list)))
                    .max_h(px(RAIL_MAX_HEIGHT))
                    .p(px(RAIL_PADDING))
                    .rounded(px(14.0))
                    .bg(self.theme.plate)
                    .border(px(0.5))
                    .border_color(self.theme.plate_edge)
                    .flex()
                    .flex_col()
                    .gap(px(RAIL_PADDING))
                    .child(toggle)
                    .child(items),
            )
            .into_any_element()
    }

    fn rail_items(
        &mut self,
        range: Range<usize>,
        list: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if let Some(tiles) = self.tiles.as_mut() {
            let evicted = tiles.want(range.clone(), range.len().max(1), &self.shown);
            free(window, evicted);
        }
        let indices: Vec<usize> = range
            .filter_map(|position| self.shown.get(position).copied())
            .collect();
        indices
            .into_iter()
            .map(|index| self.rail_item(index, list, cx))
            .collect()
    }

    fn thumb(&mut self, index: usize, (width, height): (f32, f32)) -> AnyElement {
        let panel = self.theme.side;
        let image = match self.tiles.as_mut().map(|tiles| tiles.tile(index)) {
            Some(Tile::Ready(pixels)) => Some(
                img(ImageSource::Render(pixels.image.clone()))
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            ),
            _ => None,
        };
        div()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .rounded(px(6.0))
            .overflow_hidden()
            .bg(panel)
            .children(image)
            .into_any_element()
    }

    fn rail_item(&mut self, index: usize, list: bool, cx: &mut Context<Self>) -> AnyElement {
        let active = self.selection.cursor() == Some(index);
        let marker = self.theme.marker;
        let ink = self.theme.ink;
        let name = self.photos[index].name.clone();
        let select =
            cx.listener(move |this, _: &ClickEvent, window, cx| this.select(index, window, cx));
        if list {
            let thumb = self.thumb(index, ROW_THUMB);
            return div()
                .id(("preview-rail-row", index))
                .pb(px(ROW_GAP))
                .child(
                    div()
                        .id(("preview-rail-row-option", index))
                        .role(Role::ListBoxOption)
                        .aria_label(name.clone())
                        .aria_selected(active)
                        .min_h(px(ROW_HEIGHT))
                        .p(px(4.0))
                        .rounded(px(8.0))
                        .when(active, |row| row.bg(marker.opacity(0.2)))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(thumb)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.0))
                                .text_color(ink)
                                .line_clamp(2)
                                .text_ellipsis_middle()
                                .child(name),
                        ),
                )
                .cursor_pointer()
                .on_click(select)
                .into_any_element();
        }
        let thumb = self.thumb(index, THUMB);
        div()
            .id(("preview-rail-thumb", index))
            .pb(px(THUMB_GAP))
            .flex()
            .justify_center()
            .child(
                div()
                    .id(("preview-rail-thumb-option", index))
                    .role(Role::ListBoxOption)
                    .aria_label(name)
                    .aria_selected(active)
                    .relative()
                    .child(thumb)
                    .when(active, |cell| {
                        cell.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(px(6.0))
                                .border_2()
                                .border_color(marker),
                        )
                    }),
            )
            .cursor_pointer()
            .on_click(select)
            .into_any_element()
    }

    pub(crate) fn preview_full(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stage = div()
            .id("preview")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(self.theme.base)
            .child(self.photo())
            .child(self.rail(cx))
            .child(self.header(cx));
        let inspector = self.info_open.then(|| self.inspector(cx));
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .child(stage)
            .children(inspector)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rail_list_grows_with_photos_up_to_the_panel_cap() {
        assert_eq!(rail_list_height(false, 2), 132.0);
        assert_eq!(rail_list_height(false, 500), 418.0);
        assert_eq!(rail_list_height(true, 1), 54.0);
    }
}
