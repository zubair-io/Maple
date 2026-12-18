//! The bar above the grid, as the Apple app's Mac toolbar lays it out: the fill/fit and
//! multi-select buttons (and the sidebar button while the sidebar is hidden), then the
//! filter chips. On Windows and Linux the menu bar drawn from the command table leads
//! the bar; macOS shows the same menus in its own menu bar.
use gpui::{
    accesskit::Role, anchored, deferred, div, point, prelude::*, px, AnchoredPositionMode,
    AnyElement, App, ClickEvent, Context, Div, SharedString, Stateful, Window,
};

use crate::{
    app::Browser,
    commands::{self, MenuName},
    filter::GridFilter,
    icons::icon,
    theme::{self, Theme},
};

/// The height of the Mac's unified title bar and toolbar.
pub const TOP_BAR_HEIGHT: f32 = 52.0;
const BUTTON: f32 = 36.0;
/// Clears the window buttons macOS draws over the bar when the sidebar is hidden.
const TRAFFIC_LIGHTS_WIDTH: f32 = 78.0;
const MENU_WIDTH: f32 = 240.0;
const MENU_TITLE_HEIGHT: f32 = 28.0;
const CHIP_HEIGHT: f32 = 28.0;

pub const IN_WINDOW_MENUS: bool = !cfg!(target_os = "macos");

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
    pub(crate) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let lead = if !self.sidebar_visible && cfg!(target_os = "macos") {
            TRAFFIC_LIGHTS_WIDTH
        } else {
            theme::space(1)
        };
        let (fit_glyph, fit_label) = if self.fit {
            ("expand_all", "Fill cells with images")
        } else {
            ("collapse_all", "Fit images to cell")
        };
        let (select_glyph, select_label) = if self.select_mode {
            ("check", "Exit selection mode")
        } else {
            (
                "check_box",
                "Enter multi-select mode to choose images for panorama merge",
            )
        };
        div()
            .id("toolbar")
            .role(Role::Toolbar)
            .flex()
            .items_center()
            .gap(px(theme::space(1)))
            .pl(px(lead))
            .pr(px(theme::space(1) + crate::window_controls::WIDTH))
            .h(px(TOP_BAR_HEIGHT))
            .flex_none()
            .bg(theme.bar)
            .window_control_area(gpui::WindowControlArea::Drag)
            .when(IN_WINDOW_MENUS, |bar| {
                bar.child(
                    div()
                        .id("menu-bar")
                        .role(Role::MenuBar)
                        .aria_label("Menu")
                        .flex()
                        .children(MenuName::ALL.map(|menu| self.menu_title(menu, cx))),
                )
            })
            .when(!self.sidebar_visible, |bar| {
                bar.child(circle_button(
                    "show-sidebar",
                    "dock_to_left",
                    "Show sidebar",
                    theme,
                    cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)),
                ))
            })
            .child(circle_button(
                "browse-grid-display-mode-toggle",
                fit_glyph,
                fit_label,
                theme,
                cx.listener(|this, _, _, cx| {
                    this.fit = !this.fit;
                    cx.notify();
                }),
            ))
            .child(circle_button(
                "multi-select-toggle",
                select_glyph,
                select_label,
                theme,
                cx.listener(|this, _, _, cx| this.toggle_select_mode(cx)),
            ))
    }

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

    fn menu_title(&self, menu: MenuName, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let open = self.open_menu == Some(menu);
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .id(menu.title())
                    .role(Role::MenuItem)
                    .aria_label(menu.title())
                    .aria_expanded(open)
                    .px(px(theme::space(2)))
                    .py(px(theme::space(0)))
                    .rounded(px(theme::radius("control")))
                    .when(open, |title| title.bg(theme.raised))
                    .hover(|style| style.bg(theme.raised))
                    .cursor_pointer()
                    .occlude()
                    .child(menu.title())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_menu = (this.open_menu != Some(menu)).then_some(menu);
                        cx.notify();
                    })),
            )
            .when(open, |title| {
                title.child(deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .position(point(px(0.0), px(MENU_TITLE_HEIGHT)))
                        .snap_to_window()
                        .child(self.menu_list(menu, cx)),
                ))
            })
            .into_any_element()
    }

    fn menu_list(&self, menu: MenuName, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        div()
            .id("menu-list")
            .role(Role::Menu)
            .aria_label(menu.title())
            .w(px(MENU_WIDTH))
            .p(px(theme::space(1)))
            .bg(theme.raised)
            .border_1()
            .border_color(theme.line)
            .rounded(px(theme::radius("control")))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.open_menu = None;
                cx.notify();
            }))
            .children(commands::listed_under(menu).map(|command| {
                let shown = command
                    .keys
                    .first()
                    .map(|key| key.shown())
                    .unwrap_or_default();
                div()
                    .id(command.label)
                    .role(Role::MenuItem)
                    .aria_label(command.label)
                    .aria_keyshortcuts(shown.clone())
                    .flex()
                    .justify_between()
                    .px(px(theme::space(2)))
                    .py(px(theme::space(1)))
                    .rounded(px(theme::radius("control")))
                    .hover(|style| style.bg(theme.line))
                    .cursor_pointer()
                    .child(command.label)
                    .child(div().text_color(theme.ink_muted).child(shown))
                    .on_click(cx.listener(move |this, _, window: &mut Window, cx| {
                        this.open_menu = None;
                        window.dispatch_action((command.action)(), cx);
                        cx.notify();
                    }))
            }))
    }
}
