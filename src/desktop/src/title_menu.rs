//! The menus that open from the folder head, the editor and the selection bar.
//! The folder's More holds New Folder, Inspect, the view options and the menu bar's commands;
//! macOS also lists the commands in its own menu bar.
use gpui::{
    accesskit::Role, anchored, deferred, div, point, prelude::*, px, Anchor, AnchoredPositionMode,
    AnyElement, Context, FontWeight, SharedString, Window,
};

use crate::{
    app::Browser,
    arranging::{GROUPS, SORTS},
    chrome::eyebrow,
    commands::{self, Command, MenuName},
    folder_naming::Kind,
    grid::TileSize,
    theme::{self, Theme},
};

const MENU_WIDTH: f32 = 260.0;
/// More holds every view option; past this it scrolls rather than leave the window.
const MENU_MAX_HEIGHT: f32 = 560.0;
const MORE_SECTIONS: [MenuName; 3] = [MenuName::File, MenuName::Edit, MenuName::View];
/// The commands that lead More: a narrow window has no sidebar to offer them.
const LEADING: [&str; 2] = [crate::sidebar::ADD_FOLDER, crate::sidebar::OPEN_PHOTO];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TitleMenu {
    More,
    /// More in the editor's header.
    Editor,
    /// More on the editor's tool rail.
    Tools,
    /// The stars on the selection bar.
    Rate,
}

impl TitleMenu {
    fn label(self) -> &'static str {
        match self {
            Self::More | Self::Editor => "More",
            Self::Tools => "More tools",
            Self::Rate => "Rate",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::More | Self::Editor | Self::Tools => "more_horiz",
            Self::Rate => "star_filled",
        }
    }
}

fn section(title: &str, theme: &Theme) -> AnyElement {
    let caps = theme::type_role("caps");
    div()
        .px(px(theme::space(2)))
        .pt(px(theme::space(1)))
        .pb(px(theme::space(0)))
        .text_size(px(f32::from(caps.size)))
        .font_weight(FontWeight::BLACK)
        .text_color(theme.ink_muted)
        .child(eyebrow(title))
        .into_any_element()
}

impl Browser {
    pub(crate) fn title_menu_button(&self, menu: TitleMenu, cx: &mut Context<Self>) -> AnyElement {
        let open = self.title_menu == Some(menu);
        let target = f32::from(raw_core::transit_tokens::TRANSIT_TARGET);
        // Measured from under the button. The selection bar sits at the window's foot, so
        // its menu opens upwards.
        let (anchor, at) = match menu {
            TitleMenu::Rate => (
                Anchor::BottomLeft,
                point(px(0.0), px(-target - theme::space(1))),
            ),
            _ => (Anchor::TopRight, point(px(target), px(theme::space(0)))),
        };
        div()
            .flex_none()
            .child(
                self.title_button(
                    menu.label(),
                    menu.glyph(),
                    menu.label(),
                    open,
                    cx.listener(move |this, _, _, cx| {
                        this.title_menu = (this.title_menu != Some(menu)).then_some(menu);
                        cx.notify();
                    }),
                )
                .aria_expanded(open),
            )
            .when(open, |button| {
                button.child(deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .anchor(anchor)
                        .position(at)
                        .snap_to_window()
                        .child(self.title_menu_list(menu, cx)),
                ))
            })
            .into_any_element()
    }

    pub(crate) fn title_menu_list(
        &self,
        menu: TitleMenu,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let rows = match menu {
            TitleMenu::More => self.folder_more_rows(cx),
            TitleMenu::Editor => self.editor_more_rows(cx),
            TitleMenu::Tools => self.editor_tool_rows(cx),
            TitleMenu::Rate => self.rating_rows(cx),
        };
        div()
            .id("title-menu")
            .role(Role::Menu)
            .aria_label(menu.label())
            .w(px(MENU_WIDTH))
            .max_h(px(MENU_MAX_HEIGHT))
            .overflow_y_scroll()
            .p(px(theme::space(1)))
            .bg(theme.raised)
            .border_1()
            .border_color(theme.line)
            .rounded(px(theme::radius("control")))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.title_menu = None;
                cx.notify();
            }))
            .children(rows)
    }

    pub(crate) fn menu_row(
        &self,
        label: impl Into<SharedString>,
        trailing: impl Into<SharedString>,
        current: Option<bool>,
        cx: &mut Context<Self>,
        chosen: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let theme = &self.theme;
        let label: SharedString = label.into();
        let trailing: SharedString = trailing.into();
        let line = theme.line;
        div()
            .id(label.clone())
            .role(if current.is_some() {
                Role::MenuItemRadio
            } else {
                Role::MenuItem
            })
            .aria_label(label.clone())
            .when_some(current, |row, current| row.aria_selected(current))
            .when(!trailing.is_empty(), |row| {
                row.aria_keyshortcuts(trailing.clone())
            })
            .flex()
            .items_center()
            .gap(px(theme::space(1)))
            .px(px(theme::space(2)))
            .py(px(theme::space(1)))
            .rounded(px(theme::radius("control")))
            .hover(move |row| row.bg(line))
            .cursor_pointer()
            .child(div().flex_1().child(label))
            .when(current == Some(true), |row| {
                row.child(div().size(px(6.0)).rounded_full().bg(theme.active))
            })
            .child(div().text_color(theme.ink_muted).child(trailing))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.title_menu = None;
                chosen(this, window, cx);
                cx.notify();
            }))
            .into_any_element()
    }

    /// More over the folder: what the checked photos can do, the ways to bring
    /// photos in, New Folder, Inspect, the view options, then the other commands.
    fn folder_more_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let inspect = self.menu_row("Inspect", "", Some(self.inspecting()), cx, |this, _, cx| {
            this.toggle_inspect(cx)
        });
        let rule = div()
            .my(px(theme::space(0)))
            .h(px(1.0))
            .bg(self.theme.line)
            .into_any_element();
        let opening: Vec<_> = commands::in_menu(MenuName::File)
            .filter(|command| LEADING.contains(&command.label))
            .map(|command| self.command_row(command, cx))
            .collect();
        self.selection_rows(cx)
            .into_iter()
            .chain(opening)
            .chain(self.new_folder_row(cx))
            .chain(std::iter::once(inspect))
            .chain(self.view_rows(cx))
            .chain(std::iter::once(rule))
            .chain(self.more_rows(&MORE_SECTIONS, cx))
            .collect()
    }

    fn command_row(&self, command: &'static Command, cx: &mut Context<Self>) -> AnyElement {
        let shown = command
            .keys
            .first()
            .map(|key| key.shown())
            .unwrap_or_default();
        self.menu_row(command.label, shown, None, cx, move |_, window, cx| {
            window.dispatch_action((command.action)(), cx)
        })
    }

    fn new_folder_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let folder = self.folder.clone()?;
        Some(
            self.menu_row("New Folder", "", None, cx, move |this, window, cx| {
                this.ask_for_name(Kind::New, &folder, window, cx)
            }),
        )
    }

    pub(crate) fn set_tile_size(&mut self, size: TileSize, cx: &mut Context<Self>) {
        self.tile_size = size;
        self.save_setting(|settings| settings.thumbnail_size = Some(size.edge()));
        cx.notify();
    }

    pub(crate) fn step_tile_size(&mut self, larger: bool, cx: &mut Context<Self>) {
        self.set_tile_size(self.tile_size.stepped(larger), cx);
    }

    fn view_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let view = self.grid_menu.arranging.view;
        let groups = GROUPS.map(|(group, _, label)| {
            self.menu_row(
                label,
                "",
                Some(view.group == group),
                cx,
                move |this, _, cx| this.set_view(|view| view.group = group, cx),
            )
        });
        let sorts = SORTS.map(|(sort, _, label)| {
            let current = view.sort == sort;
            let direction = match (current, view.ascending) {
                (false, _) => "",
                (true, true) => "\u{2191}",
                (true, false) => "\u{2193}",
            };
            self.menu_row(label, direction, Some(current), cx, move |this, _, cx| {
                this.choose_sort(sort, cx)
            })
        });
        let sizes = TileSize::ALL.map(|size| {
            let keys = match size {
                TileSize::Small => commands::Key::Primary("-").shown(),
                TileSize::Medium => String::new(),
                TileSize::Large => commands::Key::Primary("=").shown(),
            };
            self.menu_row(
                size.name(),
                keys,
                Some(self.tile_size == size),
                cx,
                move |this, _, cx| this.set_tile_size(size, cx),
            )
        });
        let views = [("Grid", false), ("List", true)].map(|(label, list)| {
            self.menu_row(
                label,
                "",
                Some(self.grid_menu.list == list),
                cx,
                move |this, _, _| {
                    this.grid_menu.list = list;
                    this.save_view();
                    this.regrid();
                },
            )
        });
        let kept = self.folder.as_deref().map(|folder| {
            section(
                &format!("Kept for {}", crate::folder_menu::name_of(folder)),
                theme,
            )
        });
        std::iter::once(section("View", theme))
            .chain(views)
            .chain(std::iter::once(section("Group by", theme)))
            .chain(groups)
            .chain(std::iter::once(section("Sort by", theme)))
            .chain(sorts)
            .chain(std::iter::once(section("Size", theme)))
            .chain(sizes)
            .chain(kept)
            .collect()
    }

    pub(crate) fn more_rows(
        &self,
        sections: &[MenuName],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = &self.theme;
        sections
            .iter()
            .copied()
            .enumerate()
            .flat_map(|(position, menu)| {
                let rule = (position > 0).then(|| {
                    div()
                        .my(px(theme::space(0)))
                        .h(px(1.0))
                        .bg(theme.line)
                        .into_any_element()
                });
                let rows = commands::in_menu(menu)
                    .filter(|command| !LEADING.contains(&command.label))
                    .map(|command| self.command_row(command, cx));
                rule.into_iter().chain(rows.collect::<Vec<_>>())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_holds_the_window_commands_and_leaves_photo_keys_to_the_photo() {
        let labels: Vec<_> = MORE_SECTIONS
            .into_iter()
            .flat_map(commands::in_menu)
            .map(|command| command.label)
            .collect();
        for expected in ["Settings\u{2026}", "Undo", "Toggle Sidebar"] {
            assert!(labels.contains(&expected), "{expected}");
        }
        assert!(LEADING.iter().all(|label| labels.contains(label)));
        assert!(!labels.contains(&"Pick"));
        assert!(!labels.contains(&"Zoom In"));
    }
}
