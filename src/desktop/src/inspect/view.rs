//! The Inspect panel as drawn: the heading, the photo or a mosaic of the first four,
//! the stars, Pick / Unflag / Reject, the facts, and the actions at its foot.
use gpui::{
    accesskit::Role, div, img, prelude::*, px, AnyElement, Context, FontWeight, ImageSource,
    ObjectFit, SharedString,
};
use maple_sidecar::Flag;

use super::{facts_of_many, facts_of_one, shared_flag, shared_rating, WIDTH};
use crate::{
    app::Browser,
    culling::{Change, Culling},
    icons::icon,
    info_panel::next_rating,
    library::Photo,
    theme::{self, radius, space},
    tiles::Tile,
};

const STARS: u8 = 5;
const LABEL_COLUMN: f32 = 70.0;
const MOSAIC: usize = 4;

fn target() -> f32 {
    f32::from(raw_core::transit_tokens::TRANSIT_TARGET)
}

impl Browser {
    pub(crate) fn inspect_panel(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.inspecting() {
            return None;
        }
        self.read_inspected(cx);
        let chosen = self.inspected();
        let images: Vec<AnyElement> = chosen
            .iter()
            .take(MOSAIC)
            .map(|&index| self.inspect_image(index))
            .collect();
        let theme = &self.theme;
        let photos: Vec<&Photo> = chosen
            .iter()
            .filter_map(|&index| self.photos.get(index))
            .collect();
        let culling: Vec<Culling> = chosen
            .iter()
            .map(|&index| self.culling.get(index).cloned().unwrap_or_default())
            .collect();
        let rows = self.inspected_rows(&photos);
        let (subject, note, facts) = match photos.as_slice() {
            [] => (
                "nothing selected".to_owned(),
                "Click a photo to inspect it".to_owned(),
                Vec::new(),
            ),
            [photo] => (
                photo.name.clone(),
                self.folder
                    .as_deref()
                    .map(crate::folder_menu::name_of)
                    .unwrap_or_default(),
                facts_of_one(
                    photo,
                    &culling[0],
                    rows.first().map_or(&[], |rows| rows.as_slice()),
                ),
            ),
            several => (
                format!("{} photos", several.len()),
                "Changes apply to all of them".to_owned(),
                facts_of_many(several, &culling, rows),
            ),
        };
        let title = theme::type_role("title");
        let heading = div()
            .flex()
            .items_start()
            .gap(px(space(1)))
            .child(
                div()
                    .id("inspect-heading")
                    .role(Role::Heading)
                    .aria_label(SharedString::from(format!("Inspect: {subject}")))
                    .flex_1()
                    .min_w_0()
                    .text_size(px(f32::from(title.size)))
                    .line_height(px(f32::from(title.line_height)))
                    .child(div().font_weight(FontWeight::BOLD).child("Inspect:"))
                    .child(
                        div()
                            .font_weight(FontWeight::LIGHT)
                            .font_family(crate::theme::LIGHT_FAMILY)
                            .text_color(theme.ink_muted)
                            .truncate()
                            .child(subject),
                    )
                    .child(
                        div()
                            .text_size(px(f32::from(theme::type_role("caption").size)))
                            .line_height(px(space(4)))
                            .text_color(theme.ink_muted)
                            .child(note),
                    ),
            )
            .child(
                div()
                    .id("inspect-close")
                    .role(Role::Button)
                    .aria_label("Close Inspect")
                    .size(px(target()))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_inspect(cx)))
                    .child(icon("close", 18.0, theme.ink)),
            );
        let several = images.len() > 1;
        let picture = (!images.is_empty()).then(|| {
            div()
                .w_full()
                .h(px(WIDTH * 2.0 / 3.0))
                .flex()
                .flex_wrap()
                .children(images.into_iter().map(|image| {
                    div()
                        .when(several, |cell| cell.w_1_2().h_1_2())
                        .when(!several, |cell| cell.size_full())
                        .overflow_hidden()
                        .child(image)
                }))
        });
        let facts = facts.into_iter().map(|(label, value)| {
            div()
                .flex()
                .gap(px(space(2)))
                .child(
                    div()
                        .w(px(LABEL_COLUMN))
                        .flex_none()
                        .text_color(theme.ink_muted)
                        .child(label),
                )
                .child(div().flex_1().min_w_0().child(value))
        });
        let body = (!photos.is_empty()).then(|| {
            div()
                .px(px(space(3)))
                .flex()
                .flex_col()
                .gap(px(space(3)))
                .child(self.inspect_stars(shared_rating(&culling), cx))
                .child(self.inspect_flags(shared_flag(&culling), cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(space(0)))
                        .text_size(px(f32::from(theme::type_role("callout").size)))
                        .children(facts),
                )
                .child(self.inspect_actions(photos.len(), cx))
        });
        Some(
            div()
                .id("inspect-panel")
                .role(Role::Complementary)
                .aria_label("Inspect")
                .w(px(WIDTH))
                .flex_none()
                .h_full()
                .overflow_y_scroll()
                .bg(theme.side)
                .border_l_1()
                .border_color(theme.line)
                .pb(px(space(3)))
                .flex()
                .flex_col()
                .gap(px(space(3)))
                .child(
                    div()
                        .px(px(space(3)))
                        .pt(px(crate::title_row::CAPTION_HEIGHT))
                        .child(heading),
                )
                .children(picture)
                .children(body)
                .into_any_element(),
        )
    }

    fn inspect_image(&mut self, index: usize) -> AnyElement {
        match self.tiles.as_mut().map(|tiles| tiles.tile(index)) {
            Some(Tile::Ready(pixels)) => img(ImageSource::Render(pixels.image.clone()))
                .size_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            _ => div().size_full().bg(self.theme.raised).into_any_element(),
        }
    }

    fn inspect_stars(&self, shared: Option<u8>, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let rating = shared.unwrap_or(0);
        let stars = (1..=STARS).map(|star| {
            div()
                .id(SharedString::from(format!("inspect-star-{star}")))
                .role(Role::Button)
                .aria_label(if star == 1 {
                    "1 star".to_owned()
                } else {
                    format!("{star} stars")
                })
                .size(px(target()))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(Change::Rating(next_rating(rating, star)), cx)
                }))
                .child(if star <= rating {
                    icon("star_filled", 18.0, theme.ink)
                } else {
                    icon("star", 18.0, theme.ink_muted)
                })
        });
        div()
            .id("inspect-stars")
            .aria_label(match shared {
                Some(rating) => format!("Rating, {rating} of {STARS} stars"),
                None => "Rating, mixed".to_owned(),
            })
            .flex()
            .items_center()
            .children(stars)
            .when(shared.is_none(), |row| {
                row.child(
                    div()
                        .pl(px(space(1)))
                        .text_color(theme.ink_muted)
                        .child("Mixed"),
                )
            })
    }

    fn inspect_flags(&self, shared: Option<Flag>, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let buttons = [
            (Flag::Pick, "Pick", "flag"),
            (Flag::Unflagged, "Unflag", "minimize"),
            (Flag::Reject, "Reject", "block"),
        ]
        .map(|(flag, label, glyph)| {
            let on = shared == Some(flag) && flag != Flag::Unflagged;
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(label)
                .aria_selected(on)
                .flex_1()
                .min_h(px(target()))
                .py(px(space(0)))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.0))
                .rounded(px(radius("control")))
                .border_1()
                .border_color(if on { theme.marker } else { theme.raised })
                .bg(if on { theme.selected } else { theme.raised })
                .text_size(px(f32::from(theme::type_role("label").size)))
                .font_weight(FontWeight::BOLD)
                .text_color(if on { theme.ink } else { theme.ink_muted })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.change(Change::Flag(flag), cx)))
                .child(icon(
                    glyph,
                    16.0,
                    if on { theme.ink } else { theme.ink_muted },
                ))
                .child(label)
        });
        div()
            .id("inspect-flags")
            .role(Role::RadioGroup)
            .aria_label("Flag")
            .flex()
            .gap(px(space(0)))
            .children(buttons)
    }

    /// One photo: Edit and Open. Several: Export and Move to….
    fn inspect_actions(&self, count: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .min_h(px(target()))
                .px(px(space(3)))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius("control")))
                .text_size(px(f32::from(theme::type_role("label").size)))
                .font_weight(FontWeight::BOLD)
                .cursor_pointer()
                .when(primary, |button| {
                    button.flex_1().bg(theme.ink).text_color(theme.base)
                })
                .child(label)
        };
        let row = div().flex().items_center().gap(px(space(1)));
        if count == 1 {
            row.child(button("inspect-edit", "Edit", true).on_click(cx.listener(
                |this, _, window, cx| {
                    this.open_inspected(window, cx);
                    this.edit(window, cx);
                },
            )))
            .child(
                button("inspect-open", "Open", false)
                    .on_click(cx.listener(|this, _, window, cx| this.open_inspected(window, cx))),
            )
        } else {
            row.child(
                button("inspect-export", "Export", true)
                    .on_click(cx.listener(|this, _, _, cx| this.export_selected(cx))),
            )
            .child(
                button("inspect-move", "Move to\u{2026}", false)
                    .on_click(cx.listener(|this, _, window, cx| this.begin_photo_move(window, cx))),
            )
        }
    }
}
