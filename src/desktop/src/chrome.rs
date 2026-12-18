//! The filter chips over the grid, and the small pieces of chrome other bars share.
use gpui::{
    accesskit::Role, div, prelude::*, px, App, ClickEvent, Context, Div, SharedString, Stateful,
    Window,
};

use crate::{app::Browser, filter::GridFilter, icons::icon, theme::Theme};

/// The height of the Mac's unified title bar and toolbar.
pub const TOP_BAR_HEIGHT: f32 = 52.0;
const BUTTON: f32 = 36.0;
const CHIP_HEIGHT: f32 = 28.0;

/// A border of half a point, the hairline the Apple app strokes chips with.
pub fn hairline<E: Styled>(mut element: E) -> E {
    let widths = &mut element.style().border_widths;
    let half = Some(px(0.5).into());
    (widths.top, widths.right, widths.bottom, widths.left) = (half, half, half, half);
    element
}

/// One of the Mac toolbar's round buttons.
pub fn circle_button(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    hairline(
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .size(px(BUTTON))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(theme.glass)
            .border_color(theme.line)
            .cursor_pointer()
            // A window drag area underneath takes the press on Windows unless hidden.
            .occlude()
            .on_click(on_click)
            .child(icon(glyph, 16.0, theme.ink_muted)),
    )
}

/// Letter-spaced caps for section titles: GPUI has no tracking, so thin spaces stand in.
/// GridFilterBar's capsule: tinted with the marker colour while it is the one chosen.
pub(crate) fn pill(
    label: impl Into<SharedString>,
    active: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let label: SharedString = label.into();
    hairline(
        div()
            .id(label.clone())
            .role(Role::Button)
            .aria_label(label.clone())
            .aria_selected(active)
            .min_h(px(CHIP_HEIGHT))
            .px(px(10.0))
            .flex()
            .items_center()
            .rounded_full()
            .font_family(".SystemUIFont")
            .text_size(px(11.0))
            .font_weight(gpui::FontWeight::BOLD)
            .cursor_pointer()
            .map(|chip| {
                if active {
                    chip.text_color(theme.marker)
                        .bg(theme.marker.opacity(0.22))
                        .border_color(theme.marker)
                } else {
                    chip.text_color(theme.ink_muted)
                        .bg(theme.float)
                        .border_color(theme.line)
                }
            })
            .child(label),
    )
}

pub fn eyebrow(text: &str) -> String {
    text.to_uppercase()
        .chars()
        .map(String::from)
        .collect::<Vec<_>>()
        .join("\u{2009}")
}

impl Browser {
    pub(crate) fn filter_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        div()
            .id("grid-filter-bar")
            .role(Role::RadioGroup)
            .aria_label("Filter photos")
            .flex()
            .flex_none()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(8.0))
            .bg(theme.bar)
            .children(GridFilter::ALL.map(|filter| {
                pill(filter.label(), self.filter == filter, theme)
                    .role(Role::RadioButton)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)))
            }))
            .child(div().flex_1())
            .children(self.search_controls(cx))
    }
}
