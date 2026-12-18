//! Minimize, maximize and close for Windows, where the transparent title bar leaves the window
//! without them. Each button is only a hit-test area: Windows runs the click itself, so Snap
//! layouts and the system's own hover timing keep working.
use gpui::{Div, Window};

use crate::theme::Theme;

/// The width the buttons cover at the window's top right; none off Windows.
pub const WIDTH: f32 = if cfg!(target_os = "windows") {
    BUTTON_WIDTH * 3.0
} else {
    0.0
};
/// The size Windows 11 draws its own caption buttons at.
const BUTTON_WIDTH: f32 = 46.0;

/// `root` with the buttons laid over its top right corner on Windows.
#[cfg(not(target_os = "windows"))]
pub fn over(root: Div, _: &Theme, _: &Window) -> Div {
    root
}

#[cfg(target_os = "windows")]
pub fn over(root: Div, theme: &Theme, window: &Window) -> Div {
    use gpui::{anchored, deferred, point, prelude::*, px, AnchoredPositionMode};
    let left = window.viewport_size().width - px(WIDTH);
    // Above a sheet's scrim, so Close still closes the window while a sheet is up.
    root.child(
        deferred(
            anchored()
                .position_mode(AnchoredPositionMode::Window)
                .position(point(left, px(0.0)))
                .child(windows::strip(theme, window)),
        )
        .with_priority(2),
    )
}

#[cfg(target_os = "windows")]
mod windows {
    use gpui::{accesskit::Role, div, prelude::*, px, Div, Stateful, Window, WindowControlArea};

    use super::BUTTON_WIDTH;
    use crate::{icons::icon, theme::Theme};

    const BUTTON_HEIGHT: f32 = 32.0;
    const GLYPH: f32 = 16.0;

    fn button(
        id: &'static str,
        glyph: &'static str,
        label: &'static str,
        area: WindowControlArea,
        theme: &Theme,
    ) -> Stateful<Div> {
        let closes = matches!(area, WindowControlArea::Close);
        let (hover_fill, hover_ink) = if closes {
            (theme.error_text, theme.base)
        } else {
            (theme.raised, theme.ink)
        };
        div()
            .id(id)
            .group(id)
            .role(Role::Button)
            .aria_label(label)
            .w(px(BUTTON_WIDTH))
            .h(px(BUTTON_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            // The toolbar's drag area lies underneath and is hit-tested first unless hidden.
            .occlude()
            .window_control_area(area)
            .hover(|button| button.bg(hover_fill))
            .child(
                icon(glyph, GLYPH, theme.ink_muted)
                    .group_hover(id, |glyph| glyph.text_color(hover_ink)),
            )
    }

    pub fn strip(theme: &Theme, window: &Window) -> Div {
        let (size_glyph, size_label) = if window.is_maximized() {
            ("filter_none", "Restore")
        } else {
            ("crop_square", "Maximize")
        };
        div()
            .flex()
            .child(button(
                "window-minimize",
                "minimize",
                "Minimize",
                WindowControlArea::Min,
                theme,
            ))
            .child(button(
                "window-maximize",
                size_glyph,
                size_label,
                WindowControlArea::Max,
                theme,
            ))
            .child(button(
                "window-close",
                "close",
                "Close",
                WindowControlArea::Close,
                theme,
            ))
    }
}
