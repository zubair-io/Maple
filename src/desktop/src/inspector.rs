//! Preview's info inspector, laid out as the Mac's `InfoPanelView` there: the file name,
//! rating stars and flag, then Camera & Location. (Its histogram shows only in the editor.)
use std::sync::Arc;

use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, ClickEvent, Context, FontWeight, Hsla,
    SharedString, Window,
};
use maple_sidecar::Flag;

use crate::{
    app::{Browser, Mode},
    culling::{Change, Culling},
    diag,
    icons::icon,
    info,
    library::Photo,
};

/// The Mac's inspector ideal width (min 240, max 360).
pub const INSPECTOR_WIDTH: f32 = 280.0;
const PANEL_INSET: f32 = 16.0;
const SECTION_GAP: f32 = 16.0;
/// Wide enough for "Dimensions" in Lato 13, the longest label; SwiftUI's `Grid` sizes it the same way.
const LABEL_COLUMN: f32 = 72.0;
const STAR: f32 = 16.0;
const BADGE_STAR: f32 = 14.0;

/// Airport's value face, bundled with the app (`assets/fonts`).
pub const MONOSPACE: &str = "JetBrains Mono";

/// A tap on the rating already shown takes one star off, as `MuiRatingFlags` does.
pub fn tapped_rating(current: u8, star: u8) -> u8 {
    if star == current {
        star - 1
    } else {
        star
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
    pub(crate) fn load_facts(
        &mut self,
        index: usize,
        photo: &Photo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let photo = photo.clone();
        let read = cx
            .background_executor()
            .spawn(async move { info::read(&photo) });
        self.facts_task = Some(cx.spawn_in(window, async move |this, cx| {
            let facts = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.selection.cursor() == Some(index) {
                    this.facts = Some((index, Arc::new(facts)));
                    cx.notify();
                }
            });
        }));
    }

    pub(crate) fn toggle_info(&mut self, cx: &mut Context<Self>) {
        self.info_open = !self.info_open;
        let open = self.info_open;
        if let Some(settings) = self.settings.clone() {
            cx.background_executor()
                .spawn(async move {
                    if let Err(error) =
                        settings.update(|settings| settings.preview_info_open = Some(open))
                    {
                        diag::log(format!("settings: {error}"));
                    }
                })
                .detach();
        }
        cx.notify();
    }

    pub(crate) fn inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let shown = self
            .selection
            .cursor()
            .and_then(|index| Some((index, self.photos.get(index)?)));
        let body: Vec<AnyElement> = match shown {
            None => vec![div()
                .text_size(px(13.0))
                .text_color(theme.ink_muted)
                .child("No photo selected")
                .into_any_element()],
            Some((index, photo)) => {
                let culling = self.culling.get(index).cloned().unwrap_or_default();
                let filename = div()
                    .id("info-filename")
                    .font_family(MONOSPACE)
                    .text_size(px(12.0))
                    .text_color(theme.ink)
                    .line_clamp(2)
                    .text_ellipsis_middle()
                    .child(photo.name.clone())
                    .into_any_element();
                vec![
                    filename,
                    self.rating_flags(&culling, cx),
                    self.camera_location(index, cx),
                ]
            }
        };
        div()
            .id("info-panel")
            .role(Role::Group)
            .aria_label("Info")
            .w(px(INSPECTOR_WIDTH))
            .flex_none()
            .h_full()
            .bg(theme.side)
            .border_l_1()
            .border_color(theme.line)
            .overflow_y_scroll()
            .child(
                div()
                    .p(px(PANEL_INSET))
                    .flex()
                    .flex_col()
                    .gap(px(SECTION_GAP))
                    .children(body),
            )
            .into_any_element()
    }

    fn rating_flags(&self, culling: &Culling, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let rating = culling.rating;
        let stars = (1..=5u8).map(|star| {
            let lit = star <= rating;
            let colour = if lit { theme.star } else { theme.line };
            let glyph = if lit { "star_filled" } else { "star" };
            let label = if star == 1 {
                "1 star".to_owned()
            } else {
                format!("{star} stars")
            };
            div()
                .id(SharedString::from(format!("info-star-{star}")))
                .role(Role::Button)
                .aria_label(label)
                .cursor_pointer()
                .child(icon(glyph, STAR, colour))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let current = this.shown_culling().rating;
                    this.change_shown(Change::Rating(tapped_rating(current, star)), cx);
                }))
        });
        let badge = (rating > 0).then(|| {
            div()
                .id("info-rating-badge")
                .role(Role::Status)
                .flex()
                .items_center()
                .gap(px(2.0))
                .aria_label(format!("Rating {rating}"))
                .child(icon("star_filled", BADGE_STAR, theme.star))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.ink)
                        .child(rating.to_string()),
                )
        });
        let (flag_colour, flag_label) = match culling.flag {
            Flag::Unflagged => (theme.ink_muted, "Flag: none"),
            Flag::Pick => (theme.done, "Flag: pick"),
            Flag::Reject => (theme.error_text, "Flag: reject"),
        };
        let flag = div()
            .id("info-flag")
            .role(Role::Button)
            .aria_label(flag_label)
            .cursor_pointer()
            .child(icon("flag_filled", STAR, flag_colour))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let current = this.shown_culling().flag;
                this.change_shown(Change::Flag(next_flag(current)), cx);
            }));
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                div()
                    .id("info-rating")
                    .role(Role::Group)
                    .aria_label(format!("Rating, {rating} of 5 stars"))
                    .flex()
                    .gap(px(2.0))
                    .children(stars),
            )
            .children(badge)
            .child(flag)
            .into_any_element()
    }

    fn shown_culling(&self) -> Culling {
        self.selection
            .cursor()
            .and_then(|index| self.culling.get(index).cloned())
            .unwrap_or_default()
    }

    fn camera_location(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let facts = self
            .facts
            .as_ref()
            .filter(|(shown, _)| *shown == index)
            .map(|(_, facts)| facts.as_ref().clone())
            .unwrap_or_default();
        let rows = self
            .photos
            .get(index)
            .map(|photo| info::rows(&facts, photo))
            .unwrap_or_default();
        let grid = rows.into_iter().map(|row| {
            let is_folder = row.id == "folder";
            let value = div()
                .id(SharedString::from(format!("info-{}", row.id)))
                .flex_1()
                .min_w_0()
                .text_size(px(14.0))
                .truncate()
                .child(row.value.clone());
            let value = if is_folder {
                value
                    .role(Role::Link)
                    .text_color(theme.marker)
                    .underline()
                    .cursor_pointer()
                    .text_ellipsis_middle()
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.show(Mode::Browse, cx)),
                    )
            } else {
                value.text_color(theme.ink)
            };
            div()
                .flex()
                .items_baseline()
                .gap(px(16.0))
                .child(
                    div()
                        .w(px(LABEL_COLUMN))
                        .flex_none()
                        .text_size(px(13.0))
                        .text_color(theme.ink_muted)
                        .child(row.label),
                )
                .child(value)
        });
        section(theme.ink_muted, "Camera & Location")
            .child(div().flex().flex_col().gap(px(4.0)).children(grid))
            .into_any_element()
    }
}

/// An eyebrow header (Lato Bold 10, muted, upper case) over its content, 6 pt apart.
fn section(muted: Hsla, title: &str) -> gpui::Div {
    div().flex().flex_col().gap(px(6.0)).child(
        div()
            .text_size(px(10.0))
            .font_weight(FontWeight::BOLD)
            .text_color(muted)
            .child(title.to_uppercase()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tapping_the_shown_rating_takes_a_star_off() {
        assert_eq!(tapped_rating(3, 3), 2);
        assert_eq!(tapped_rating(3, 5), 5);
        assert_eq!(tapped_rating(1, 1), 0);
        assert_eq!(tapped_rating(0, 2), 2);
    }

    #[test]
    fn the_flag_cycles_pick_reject_none() {
        assert_eq!(next_flag(Flag::Unflagged), Flag::Pick);
        assert_eq!(next_flag(Flag::Pick), Flag::Reject);
        assert_eq!(next_flag(Flag::Reject), Flag::Unflagged);
    }
}
