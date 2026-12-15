//! The toolbar: on Windows and Linux the menu bar drawn from the command table, then the
//! folder name and status. macOS shows the same menus in its own menu bar.
use gpui::{
    accesskit::Role, anchored, deferred, div, point, prelude::*, px, AnchoredPositionMode,
    AnyElement, Context, SharedString, Window,
};

use crate::{
    app::Browser,
    commands::{self, MenuName},
    theme,
};

const TOOLBAR_HEIGHT: f32 = 44.0;
const MENU_WIDTH: f32 = 240.0;
const MENU_TITLE_HEIGHT: f32 = 28.0;

pub const IN_WINDOW_MENUS: bool = !cfg!(target_os = "macos");

impl Browser {
    pub(crate) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let folder: SharedString = self
            .folder
            .as_ref()
            .and_then(|folder| folder.file_name())
            .map_or("Maple".into(), |name| {
                name.to_string_lossy().into_owned().into()
            });
        div()
            .flex()
            .items_center()
            .gap(px(theme::space(2)))
            .px(px(theme::space(3)))
            .h(px(TOOLBAR_HEIGHT))
            .flex_none()
            .bg(theme.side)
            .border_b_1()
            .border_color(theme.line)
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
            .child(div().text_size(px(15.0)).child(folder))
            .child(
                div()
                    .text_color(theme.ink_muted)
                    .text_size(px(13.0))
                    .child(self.status.clone()),
            )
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
            .children(commands::in_menu(menu).map(|command| {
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
