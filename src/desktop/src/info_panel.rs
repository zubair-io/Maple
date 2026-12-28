//! Preview's Info panel, as the Mac draws it (InfoPanelView without the histogram): the
//! file name, the rating and flag controls, then CAMERA & LOCATION.
use gpui::{accesskit::Role, div, prelude::*, px, Context, FontWeight, SharedString};
use maple_sidecar::Flag;
use transit_gpui::scroll_area;

use crate::{app::Browser, chrome::eyebrow, culling::Change, icons::icon};

pub(crate) const PANEL_WIDTH: f32 = 280.0;
const STARS: u8 = 5;
/// The widest label, "Dimensions", at 13 pt; the Mac's grid sizes its label column to it.
const LABEL_COLUMN: f32 = 76.0;

/// MuiRatingFlags: tapping the current rating lowers it by one; the flag cycles
/// unflagged → pick → reject.
pub fn next_rating(current: u8, tapped: u8) -> u8 {
    if tapped == current {
        tapped - 1
    } else {
        tapped
    }
}

pub fn next_flag(flag: Flag) -> Flag {
    match flag {
        Flag::Unflagged => Flag::Pick,
        Flag::Pick => Flag::Reject,
        Flag::Reject => Flag::Unflagged,
    }
}

impl Browser {
    pub(crate) fn info_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let cursor = self.selection.cursor();
        let name = cursor
            .and_then(|index| self.photos.get(index))
            .map(|photo| photo.name.clone())
            .unwrap_or_default();
        let filename = self.filename_row(name, cx);
        let culling = cursor
            .and_then(|index| self.culling.get(index))
            .cloned()
            .unwrap_or_default();
        let rows = self
            .viewer
            .info
            .as_ref()
            .filter(|(index, _)| Some(*index) == cursor)
            .map(|(_, info)| info.rows.clone())
            .unwrap_or_default();
        let flag_colour = match culling.flag {
            Flag::Unflagged => theme.ink_muted,
            Flag::Pick => theme.done,
            Flag::Reject => theme.error_text,
        };
        let border = crate::theme::ui_token("border");
        let badge = (culling.rating > 0).then(|| {
            div()
                .id("info-rating-badge")
                .aria_label(format!("Rating {}", culling.rating))
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(icon("star_filled", 12.0, theme.star))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(11.0))
                        .child(culling.rating.to_string()),
                )
        });
        let stars = (1..=STARS).map(|star| {
            let lit = star <= culling.rating;
            div()
                .id(SharedString::from(format!("info-star-{star}")))
                .role(Role::Button)
                .aria_label(if star == 1 {
                    "1 star".to_owned()
                } else {
                    format!("{star} stars")
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let Some(index) = this.selection.cursor() else {
                        return;
                    };
                    let current = this.culling.get(index).map_or(0, |culling| culling.rating);
                    this.change_photos(vec![index], Change::Rating(next_rating(current, star)), cx)
                }))
                .child(if lit {
                    icon("star_filled", 16.0, theme.star)
                } else {
                    icon("star", 16.0, border)
                })
        });
        let flag = div()
            .id("info-flag")
            .role(Role::Button)
            .aria_label(match culling.flag {
                Flag::Unflagged => "Flag: None",
                Flag::Pick => "Flag: Pick",
                Flag::Reject => "Flag: Reject",
            })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(index) = this.selection.cursor() {
                    this.change_photos(vec![index], Change::Flag(next_flag(culling.flag)), cx)
                }
            }))
            .child(icon("flag_filled", 16.0, flag_colour));
        let grid = rows.into_iter().map(|(label, value)| {
            div()
                .flex()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(LABEL_COLUMN))
                        .flex_none()
                        .text_size(px(13.0))
                        .text_color(theme.ink_muted)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(14.0))
                        .child(value),
                )
        });
        div()
            .id("preview-info-panel")
            .role(Role::Complementary)
            .aria_label("Photo information")
            .w(px(PANEL_WIDTH))
            .flex_none()
            .h_full()
            .bg(theme.side)
            .child(scroll_area(
                div()
                    .id("preview-info-scroll")
                    .size_full()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(filename)
                    .child(
                        div()
                            .id("info-rating-flags")
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .id("info-stars")
                                    .flex()
                                    .gap(px(2.0))
                                    .aria_label(format!(
                                        "Rating, {} of {STARS} stars",
                                        culling.rating
                                    ))
                                    .children(stars),
                            )
                            .children(badge)
                            .child(flag),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.ink_muted)
                                    .child(eyebrow("Camera & Location")),
                            )
                            .child(div().flex().flex_col().gap(px(4.0)).children(grid)),
                    )
                    .children(self.tag_section(cx)),
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_and_flag_step_like_the_apple_apps_control() {
        assert_eq!(next_rating(0, 3), 3);
        assert_eq!(next_rating(3, 3), 2);
        assert_eq!(next_rating(3, 5), 5);
        assert_eq!(next_flag(Flag::Unflagged), Flag::Pick);
        assert_eq!(next_flag(Flag::Pick), Flag::Reject);
        assert_eq!(next_flag(Flag::Reject), Flag::Unflagged);
    }
}
