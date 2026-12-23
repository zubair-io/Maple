//! The List view of the Transit browse design: one row a photo, with a small thumbnail,
//! its name, kind, what is known about it (flag, rating, edits) and the day it changed.
use std::time::{Duration, UNIX_EPOCH};

use gpui::{
    accesskit::Role, div, img, prelude::*, px, AnyElement, ClickEvent, Context, FontWeight,
    ImageSource, MouseButton, MouseDownEvent, ObjectFit, Window,
};
use maple_browse::arrange::SortKey;
use maple_sidecar::Flag;

use crate::{
    app::{free, Browser},
    chrome::eyebrow,
    culling::{self, Culling},
    grid_groups::{Placed, Strip},
    library::{MediaKind, Photo},
    maple_trash::Day,
    theme::{self, space},
    tiles::Tile,
};

pub(crate) const ROW: f32 = 52.0;
const THUMB: (f32, f32) = (56.0, 36.0);
/// The least the name keeps when the pane is narrow; the other columns give way first.
const NAME_MIN: f32 = 160.0;
const KIND_COLUMN: f32 = 200.0;
const ABOUT_COLUMN: f32 = 300.0;
const CHANGED_COLUMN: f32 = 96.0;
const REJECTED_OPACITY: f32 = 0.32;

/// "RAW \u{b7} RAF" for a RAW file, the bare format for anything else.
pub fn kind(photo: &Photo) -> String {
    let format = crate::library::format_of(photo);
    match photo.kind {
        MediaKind::Raw => format!("RAW \u{b7} {format}"),
        MediaKind::Raster => format,
    }
}

/// "Pick \u{b7} \u{2606} 3", "Rejected", or "Not rated"; `None` for the last.
pub fn about(culling: &Culling) -> Option<String> {
    let rating = (culling.rating > 0).then(|| format!("\u{2606} {}", culling.rating));
    match culling.flag {
        Flag::Reject => Some("Rejected".to_owned()),
        Flag::Pick => Some(
            std::iter::once("Pick".to_owned())
                .chain(rating)
                .collect::<Vec<_>>()
                .join(" \u{b7} "),
        ),
        Flag::Unflagged => rating,
    }
}

pub fn changed(photo: &Photo) -> String {
    let seconds = u64::try_from(photo.modified_ns / 1_000_000_000).unwrap_or(u64::MAX);
    Day::of(UNIX_EPOCH + Duration::from_secs(seconds)).short()
}

impl Browser {
    /// The column titles; the ones the folder can be sorted by sort it when pressed.
    pub(crate) fn list_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let caps = theme::type_role("caps");
        let view = self.grid_menu.arranging.view;
        let sorting = |title: &'static str, sort: SortKey| {
            let arrow = match (view.sort == sort, view.ascending) {
                (false, _) => "",
                (true, true) => " \u{2191}",
                (true, false) => " \u{2193}",
            };
            div()
                .id(title)
                .role(Role::Button)
                .aria_label(format!("Sort by {title}"))
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(view.sort == sort, |column| column.text_color(theme.ink))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_sort(sort, cx)))
                .child(format!("{}{arrow}", eyebrow(title)))
        };
        div()
            .flex_none()
            .h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
            .flex()
            .items_center()
            .gap(px(space(2)))
            .border_b_1()
            .border_color(theme.line)
            .text_size(px(f32::from(caps.size)))
            .font_weight(FontWeight::BLACK)
            .text_color(theme.ink_muted)
            .child(div().w(px(THUMB.0)).flex_none())
            .child(
                sorting("Name", SortKey::Name)
                    .flex_1()
                    .flex_shrink_0()
                    .min_w(px(NAME_MIN)),
            )
            .child(
                div()
                    .w(px(KIND_COLUMN))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(eyebrow("Kind")),
            )
            .child(sorting("About", SortKey::Rating).w(px(ABOUT_COLUMN)))
            .child(sorting("Changed", SortKey::Changed).w(px(CHANGED_COLUMN)))
    }

    pub(crate) fn list_rows(
        &mut self,
        placed: &[Placed],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let positions: Vec<usize> = placed
            .iter()
            .filter_map(|placed| match &placed.strip {
                Strip::Photos(range) => Some(range.start),
                Strip::Header(_) | Strip::Room => None,
            })
            .collect();
        let first = positions.first().copied().unwrap_or(0);
        let visible = first..positions.last().map_or(first, |last| last + 1);
        if let Some(tiles) = self.tiles.as_mut() {
            let evicted = tiles.want(visible.clone(), visible.len().max(1), &self.shown);
            free(window, evicted);
        }
        placed
            .iter()
            .map(|placed| match &placed.strip {
                Strip::Photos(range) => self.list_row(range.start, cx),
                Strip::Header(section) => div()
                    .h(px(ROW))
                    .child(self.group_header(*section, cx))
                    .into_any_element(),
                Strip::Room => div().into_any_element(),
            })
            .collect()
    }

    fn list_row(&mut self, position: usize, cx: &mut Context<Self>) -> AnyElement {
        let index = self.shown[position];
        let image = match self.tiles.as_mut().map(|tiles| tiles.tile(index)) {
            Some(Tile::Ready(pixels)) => img(ImageSource::Render(pixels.image.clone()))
                .size_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            _ => div().size_full().into_any_element(),
        };
        let theme = &self.theme;
        let photo = &self.photos[index];
        let culling = self.culling.get(index).cloned().unwrap_or_default();
        let rejected = culling.flag == Flag::Reject;
        let selected = self.selection.contains(index) && (self.select_mode || self.inspecting());
        let about = about(&culling);
        let edited = culling.edited.then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(space(0)))
                .text_color(theme.ink_muted)
                .child(div().size(px(6.0)).rounded_full().bg(theme.changed))
                .child("Edited")
        });
        div()
            .id(index)
            .role(Role::ListBoxOption)
            .aria_label(culling::spoken(&photo.name, Some(&culling)))
            .aria_selected(selected)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(self.shown.len())
            .w_full()
            .h(px(ROW))
            .flex()
            .items_center()
            .gap(px(space(2)))
            .border_b_1()
            .border_color(theme.line)
            .text_size(px(f32::from(theme::type_role("callout").size)))
            .when(selected, |row| row.bg(theme.selected))
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.photo_clicked(index, event, window, cx)
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.open_context_menu(index, event, cx);
                }),
            )
            .child(
                div()
                    .w(px(THUMB.0))
                    .h(px(THUMB.1))
                    .flex_none()
                    .overflow_hidden()
                    .bg(theme.raised)
                    .when(rejected, |thumb| thumb.opacity(REJECTED_OPACITY))
                    .child(image),
            )
            .child(
                div()
                    .flex_1()
                    .flex_shrink_0()
                    .min_w(px(NAME_MIN))
                    .truncate()
                    .when(rejected, |name| name.text_color(theme.ink_muted))
                    .child(photo.name.clone()),
            )
            .child(
                div()
                    .w(px(KIND_COLUMN))
                    .min_w_0()
                    .truncate()
                    .child(kind(photo)),
            )
            .child(
                div()
                    .w(px(ABOUT_COLUMN))
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap(px(space(1)))
                    .when(about.is_none(), |cell| cell.text_color(theme.ink_muted))
                    .child(about.unwrap_or_else(|| "Not rated".to_owned()))
                    .children(edited),
            )
            .child(
                div()
                    .w(px(CHANGED_COLUMN))
                    .min_w_0()
                    .truncate()
                    .child(changed(photo)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn photo(name: &str, kind: MediaKind, modified_ns: u128) -> Photo {
        Photo {
            path: PathBuf::from(name),
            name: name.to_owned(),
            kind,
            modified_ns,
            size: 0,
            sidecar: None,
        }
    }

    #[test]
    fn a_row_words_the_kind_what_is_known_and_the_day_it_changed() {
        let raw = photo("DSCF4111.RAF", MediaKind::Raw, 1_796_169_600_000_000_000);
        assert_eq!(kind(&raw), "RAW \u{b7} RAF");
        assert_eq!(kind(&photo("IMG_1.heic", MediaKind::Raster, 0)), "HEIC");
        assert_eq!(changed(&raw), "2 Dec");
        let pick = Culling {
            flag: Flag::Pick,
            rating: 3,
            ..Culling::default()
        };
        assert_eq!(about(&pick).as_deref(), Some("Pick \u{b7} \u{2606} 3"));
        let reject = Culling {
            flag: Flag::Reject,
            rating: 2,
            ..Culling::default()
        };
        assert_eq!(about(&reject).as_deref(), Some("Rejected"));
        assert_eq!(about(&Culling::default()), None);
    }
}
