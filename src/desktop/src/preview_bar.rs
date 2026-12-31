//! The bar over the foot of the full-screen photo, as Transit 5.4 draws it: the photo's
//! name over one line of camera facts, the filmstrip, then the stars and Edit.
use gpui::{
    accesskit::Role, div, linear_color_stop, linear_gradient, prelude::*, px, relative, AnyElement,
    Context, FontWeight, SharedString, Window,
};

use crate::{
    app::Browser,
    culling::Change,
    icons::icon,
    info_panel::next_rating,
    theme::{ink_step, space},
};

const SIDES: f32 = 32.0;
const TOP: f32 = 56.0;
/// The path line lies under the bar.
const BOTTOM: f32 = crate::breadcrumb::HEIGHT + 12.0;
const COLUMN_GAP: f32 = 28.0;
const ROW_GAP: f32 = 12.0;
const TITLE_MIN: f32 = 280.0;
const FACTS: (f32, f32) = (12.0, 16.0);
const EDIT_TEXT: f32 = 16.0;
const STARS: u8 = 5;
const STAR_CELL: f32 = 32.0;
const EDIT: (f32, f32) = (88.0, 48.0);
const SHADE_FOOT: f32 = 0.86;
const SHADE_MIDDLE: f32 = 0.55;
const SHADE_MIDDLE_AT: f32 = 0.55;

/// How the bar lays itself out in the room the photo has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Wide,
    Medium,
    Narrow,
}

impl Tier {
    pub fn of(width: f32) -> Self {
        match width {
            width if width < 760.0 => Self::Narrow,
            width if width < 1100.0 => Self::Medium,
            _ => Self::Wide,
        }
    }

    /// A frame's width and height, then the current frame's.
    pub fn frames(self) -> ((f32, f32), (f32, f32)) {
        match self {
            Self::Wide => ((96.0, 66.0), (100.0, 88.0)),
            Self::Medium | Self::Narrow => ((72.0, 52.0), (76.0, 68.0)),
        }
    }

    fn title(self) -> (f32, f32) {
        match self {
            Self::Wide => (40.0, 44.0),
            Self::Medium | Self::Narrow => (32.0, 36.0),
        }
    }

    /// The width the filmstrip may fill.
    pub fn strip_room(self, width: f32) -> f32 {
        let inside = width - SIDES * 2.0;
        match self {
            Self::Narrow => inside,
            Self::Wide | Self::Medium => inside - COLUMN_GAP * 2.0 - TITLE_MIN - actions_width(),
        }
    }
}

fn actions_width() -> f32 {
    f32::from(STARS) * STAR_CELL + space(2) + EDIT.0
}

impl Browser {
    pub(crate) fn preview_bar(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tier = Tier::of(width);
        let strip = self.filmstrip(tier, width, window, cx);
        let title = self.preview_title(tier);
        let actions = self.preview_actions(cx);
        let shade = self.theme.photo;
        let shaded = |from: f32, to: f32| {
            linear_gradient(
                0.0,
                linear_color_stop(shade.opacity(from), 0.0),
                linear_color_stop(shade.opacity(to), 1.0),
            )
        };
        let content = match tier {
            Tier::Narrow => div()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .children(strip)
                .child(title)
                .child(actions),
            Tier::Wide | Tier::Medium => div()
                .flex()
                .items_end()
                .gap(px(COLUMN_GAP))
                .child(title)
                .children(strip)
                .child(actions),
        };
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(relative(SHADE_MIDDLE_AT))
                    .bg(shaded(SHADE_FOOT, SHADE_MIDDLE)),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .h(relative(1.0 - SHADE_MIDDLE_AT))
                    .bg(shaded(SHADE_MIDDLE, 0.0)),
            )
            .child(content.relative().pt(px(TOP)).px(px(SIDES)).pb(px(BOTTOM)))
            .into_any_element()
    }

    fn preview_title(&self, tier: Tier) -> impl IntoElement {
        let cursor = self.selection.cursor();
        let name = cursor
            .and_then(|index| self.photos.get(index))
            .map(|photo| photo.name.clone())
            .unwrap_or_default();
        let caption = self
            .viewer
            .info
            .as_ref()
            .filter(|(index, _)| Some(*index) == cursor)
            .map(|(_, info)| info.caption.clone())
            .unwrap_or_default();
        let (size, line) = tier.title();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(space(0)))
            .text_color(self.theme.plate_ink)
            .child(
                div()
                    .id("preview-filename")
                    .role(Role::Heading)
                    .aria_label(SharedString::from(name.clone()))
                    .truncate()
                    .font_weight(FontWeight::LIGHT)
                    .font_family(crate::theme::LIGHT_FAMILY)
                    .text_size(px(size))
                    .line_height(px(line))
                    .child(name),
            )
            .child(
                div()
                    .id("preview-facts")
                    .truncate()
                    .h(px(FACTS.1))
                    .text_size(px(FACTS.0))
                    .line_height(px(FACTS.1))
                    .text_color(self.theme.plate_ink.opacity(ink_step("ink_2")))
                    .child(caption),
            )
    }

    fn preview_actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let cursor = self.selection.cursor();
        let rating = cursor
            .and_then(|index| self.culling.get(index))
            .map_or(0, |culling| culling.rating);
        let stars = (1..=STARS).map(|star| {
            div()
                .id(SharedString::from(format!("preview-star-{star}")))
                .role(Role::Button)
                .aria_label(if star == 1 {
                    "1 star".to_owned()
                } else {
                    format!("{star} stars")
                })
                .w(px(STAR_CELL))
                .h(px(EDIT.1))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .occlude()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let shown = this.selection.cursor().into_iter().collect();
                    this.change_photos(shown, Change::Rating(next_rating(rating, star)), cx);
                }))
                .child(if star <= rating {
                    icon("star_filled", 20.0, theme.plate_ink)
                } else {
                    icon("star", 20.0, theme.plate_ink.opacity(ink_step("ink_3")))
                })
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(space(2)))
            .child(
                div()
                    .id("preview-stars")
                    .aria_label(format!("Rating, {rating} of {STARS} stars"))
                    .flex()
                    .items_center()
                    .children(stars),
            )
            .child(
                div()
                    .id("preview-edit")
                    .role(Role::Button)
                    .aria_label("Edit photo")
                    .min_w(px(EDIT.0))
                    .h(px(EDIT.1))
                    .px(px(space(4)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(theme.button)
                    .text_color(theme.on_button)
                    .text_size(px(EDIT_TEXT))
                    .cursor_pointer()
                    .occlude()
                    .on_click(cx.listener(|this, _, window, cx| this.edit(window, cx)))
                    .child("Edit"),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::Tier;

    #[test]
    fn the_bar_changes_its_layout_at_the_design_widths() {
        assert_eq!(Tier::of(1512.0), Tier::Wide);
        assert_eq!(Tier::of(1099.0), Tier::Medium);
        assert_eq!(Tier::of(759.0), Tier::Narrow);
        assert_eq!(Tier::Narrow.strip_room(700.0), 636.0);
    }
}
