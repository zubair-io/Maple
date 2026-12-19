//! The filter chips over the grid, and the small pieces of chrome other bars share.
use gpui::{accesskit::Role, div, prelude::*, px, SharedString};

use crate::theme::Theme;

const CHIP_HEIGHT: f32 = 28.0;

/// A border of half a point, the hairline the Apple app strokes chips with.
pub fn hairline<E: Styled>(mut element: E) -> E {
    let widths = &mut element.style().border_widths;
    let half = Some(px(0.5).into());
    (widths.top, widths.right, widths.bottom, widths.left) = (half, half, half, half);
    element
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
