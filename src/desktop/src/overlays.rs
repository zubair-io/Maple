//! What floats over the window: a right-click menu, and the Mac's `MuiDialog`, asking
//! before something that can't be taken back from inside the app or asking for a name.
use gpui::{
    accesskit::Role, anchored, deferred, div, point, prelude::*, px, AnchoredPositionMode,
    AnyElement, App, BoxShadow, ClickEvent, Deferred, FontWeight, MouseButton, MouseDownEvent,
    Pixels, Point, SharedString, Window,
};

use crate::{
    chrome::hairline,
    theme::{self, Theme},
};

const MENU_WIDTH: f32 = 200.0;
const DIALOG_MAX_WIDTH: f32 = 420.0;
const SCRIM_OPACITY: f32 = 0.55;

pub(crate) type Chosen = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(crate) fn menu(
    id: &'static str,
    label: &'static str,
    position: Point<Pixels>,
    theme: &Theme,
    items: Vec<(&'static str, Chosen)>,
    dismiss: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Deferred {
    let line = theme.line;
    let list = div()
        .id(id)
        .role(Role::Menu)
        .aria_label(label)
        .w(px(MENU_WIDTH))
        .p(px(theme::space(1)))
        .bg(theme.raised)
        .border_1()
        .border_color(theme.line)
        .rounded(px(theme::radius("control")))
        .occlude()
        .on_mouse_down_out(dismiss)
        .children(items.into_iter().map(|(item, chosen)| {
            div()
                .id(item)
                .role(Role::MenuItem)
                .aria_label(item)
                .px(px(theme::space(2)))
                .py(px(theme::space(1)))
                .rounded(px(theme::radius("control")))
                .hover(move |style| style.bg(line))
                .cursor_pointer()
                .child(item)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(chosen)
        }));
    deferred(
        anchored()
            .position_mode(AnchoredPositionMode::Window)
            .position(position)
            .snap_to_window()
            .child(list),
    )
}

pub(crate) struct Dialog {
    pub title: SharedString,
    pub message: SharedString,
    pub field: Option<AnyElement>,
    pub action: SharedString,
    pub destructive: bool,
    pub enabled: bool,
}

/// A click on the scrim cancels, as Cancel does; the caller cancels on Escape.
pub(crate) fn dialog(
    asked: Dialog,
    theme: &Theme,
    window: &Window,
    cancel: impl Fn(&mut Window, &mut App) + Clone + 'static,
    confirmed: impl Fn(&mut Window, &mut App) + 'static,
) -> Deferred {
    let button = |label: SharedString| {
        div()
            .id(label.clone())
            .role(Role::Button)
            .aria_label(label.clone())
            .px(px(theme::space(2)))
            .py(px(theme::space(1)))
            .rounded(px(theme::radius("control")))
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .child(label)
    };
    let hover = theme::ui_token("surface_hover");
    let role = if asked.destructive {
        Role::AlertDialog
    } else {
        Role::Dialog
    };
    let panel = panel(asked.title.clone(), role, theme)
        .child(div().text_size(px(14.0)).child(asked.title))
        .when(!asked.message.is_empty(), |panel| {
            panel.child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme.ink_muted)
                    .child(asked.message),
            )
        })
        .children(asked.field)
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(theme::space(1)))
                .child(
                    button("Cancel".into())
                        .hover(move |style| style.bg(hover))
                        .on_click({
                            let cancel = cancel.clone();
                            move |_, window, cx| cancel(window, cx)
                        }),
                )
                .child(
                    button(asked.action)
                        .map(|button| {
                            if asked.destructive {
                                button
                                    .bg(theme::ui_token("error_bg"))
                                    .text_color(theme.error_text)
                            } else {
                                button.bg(theme::ui_token("primary"))
                            }
                        })
                        .map(|button| {
                            if asked.enabled {
                                button.on_click(move |_, window, cx| confirmed(window, cx))
                            } else {
                                button.opacity(0.5).cursor_default()
                            }
                        }),
                ),
        );
    over_scrim(panel, window, move |window, cx| cancel(window, cx))
}

/// The Mac's sheets that offer more than two answers or list what happened: a title, a
/// line under it when there is one, and the caller's rows. A click on the scrim does nothing, since each
/// one needs an answer.
pub(crate) fn sheet(
    title: SharedString,
    message: SharedString,
    rows: Vec<AnyElement>,
    theme: &Theme,
    window: &Window,
) -> Deferred {
    let panel = panel(title.clone(), Role::Dialog, theme)
        .child(div().text_size(px(14.0)).child(title))
        .when(!message.is_empty(), |panel| {
            panel.child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme.ink_muted)
                    .child(message),
            )
        })
        .children(rows);
    over_scrim(panel, window, |_, _| {})
}

/// One full-width answer on a sheet.
pub(crate) fn sheet_button(label: &'static str, theme: &Theme, chosen: Chosen) -> AnyElement {
    let hover = theme::ui_token("surface_hover");
    hairline(
        div()
            .id(label)
            .role(Role::Button)
            .aria_label(label)
            .px(px(theme::space(2)))
            .py(px(theme::space(1)))
            .rounded(px(theme::radius("control")))
            .border_color(theme.line)
            .text_size(px(14.0))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(chosen)
            .child(label),
    )
    .into_any_element()
}

/// One choice in a sheet's row of choices; `on` marks the one in force.
pub(crate) fn chip(label: &'static str, on: bool, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    let float = theme.float;
    hairline(
        div()
            .id(label)
            .role(Role::Button)
            .aria_label(label)
            .px(px(theme::space(1)))
            .py(px(4.0))
            .rounded(px(theme::radius("control")))
            .border_color(theme.line)
            .text_size(px(12.0))
            .cursor_pointer()
            .when(on, |chip| chip.bg(float).font_weight(FontWeight::SEMIBOLD))
            .child(label),
    )
}

fn panel(title: SharedString, role: Role, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    hairline(
        div()
            .id("dialog")
            .role(role)
            .aria_label(title)
            .w_full()
            .max_w(px(DIALOG_MAX_WIDTH))
            .p(px(theme::space(3)))
            .flex()
            .flex_col()
            .gap(px(theme::space(1)))
            .bg(theme.raised)
            .border_color(theme.line)
            .rounded(px(theme::radius("panel")))
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(0.4),
                offset: point(px(0.0), px(8.0)),
                blur_radius: px(24.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
    )
}

fn over_scrim(
    panel: impl IntoElement,
    window: &Window,
    missed: impl Fn(&mut Window, &mut App) + 'static,
) -> Deferred {
    let viewport = window.viewport_size();
    deferred(
        anchored()
            .position_mode(AnchoredPositionMode::Window)
            .position(point(px(0.0), px(0.0)))
            .child(
                div()
                    .id("dialog-scrim")
                    .w(viewport.width)
                    .h(viewport.height)
                    .p(px(theme::space(3)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::black().opacity(SCRIM_OPACITY))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| missed(window, cx))
                    .child(panel),
            ),
    )
    .with_priority(1)
}
