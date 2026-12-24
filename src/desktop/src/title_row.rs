//! The folder head of the Transit 5.4 design: the folder's name in big Light type, and on
//! its line the filter field, Select and More, with what the folder holds under them.
//! More holds Add, Inspect, the view options and the menu bar's commands; macOS also
//! lists the commands in its own menu bar.
use gpui::{
    accesskit::Role, anchored, deferred, div, point, prelude::*, px, Anchor, AnchoredPositionMode,
    AnyElement, ClickEvent, Context, FontWeight, SharedString, Window,
};

use crate::{
    app::Browser,
    arranging::{GROUPS, SORTS},
    chrome::eyebrow,
    commands::{self, MenuName},
    folder_naming::Kind,
    grid::TileSize,
    icons::icon,
    theme::{self, Theme},
};

/// The design's margin on both sides of the title, the filter row and the grid.
pub const MARGIN: f32 = 32.0;
/// Clears the caption buttons Windows lays over the window's top right corner.
pub(crate) const CAPTION_HEIGHT: f32 = 32.0;
/// macOS draws its traffic lights over the window's top left corner; what sits there
/// starts this far lower.
#[cfg(target_os = "macos")]
pub(crate) const TRAFFIC_LIGHTS_CLEARANCE: f32 = 28.0;
#[cfg(not(target_os = "macos"))]
pub(crate) const TRAFFIC_LIGHTS_CLEARANCE: f32 = 0.0;
const GLYPH: f32 = 20.0;
const MENU_WIDTH: f32 = 260.0;
/// More holds every view option; past this it scrolls rather than leave the window.
const MENU_MAX_HEIGHT: f32 = 560.0;
const MORE_SECTIONS: [MenuName; 3] = [MenuName::File, MenuName::Edit, MenuName::View];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TitleMenu {
    More,
    /// More in the editor's header.
    Editor,
    /// The stars on the selection bar.
    Rate,
}

impl TitleMenu {
    fn label(self) -> &'static str {
        match self {
            Self::More | Self::Editor => "More",
            Self::Rate => "Rate",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::More | Self::Editor => "more_horiz",
            Self::Rate => "star_filled",
        }
    }
}

/// "20 photos · 995 MB", or what a folder of folders holds.
pub(crate) fn holding(
    photos: usize,
    shown: usize,
    bytes: u64,
    folders: usize,
    inside: Option<usize>,
) -> String {
    if photos == 0 {
        let held = match folders {
            0 => return String::new(),
            1 => "1 folder".to_owned(),
            count => format!("{count} folders"),
        };
        return match inside {
            Some(1) => format!("{held} \u{b7} 1 photo inside"),
            Some(count) if count > 0 => format!("{held} \u{b7} {count} photos inside"),
            _ => held,
        };
    }
    let noun = if photos == 1 { "photo" } else { "photos" };
    if shown == 0 {
        return format!("No match in {photos} {noun}");
    }
    let count = if shown == photos {
        format!("{photos} {noun}")
    } else {
        format!("{shown} of {photos} {noun}")
    };
    format!("{count} \u{b7} {}", size(bytes))
}

pub(crate) fn size(bytes: u64) -> String {
    const MB: f64 = 1_000_000.0;
    let megabytes = bytes as f64 / MB;
    if megabytes >= 1000.0 {
        format!("{:.1} GB", megabytes / 1000.0)
    } else if megabytes >= 1.0 {
        format!("{megabytes:.0} MB")
    } else {
        format!("{:.0} KB", bytes as f64 / 1000.0)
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
    pub(crate) fn title_row(&self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let title = theme::type_role(if narrow { "display_s" } else { "display" });
        let callout = theme::type_role("callout");
        let name = self
            .folder
            .as_deref()
            .map(crate::folder_menu::name_of)
            .unwrap_or_else(|| "Maple".to_owned());
        let size_of = |photos: &[usize]| photos.iter().map(|&index| self.photos[index].size).sum();
        let chosen = self.inspected();
        let holding = if self.inspecting() && chosen.len() > 1 {
            format!(
                "{} \u{b7} {}",
                crate::selection_bar::count_label(chosen.len()),
                size(size_of(&chosen))
            )
        } else {
            let held = holding(
                self.photos.len(),
                if self.waits_for_sidecars() {
                    self.photos.len()
                } else {
                    self.grid_menu.arranging.matched.len()
                },
                size_of(&self.grid_menu.arranging.matched),
                self.subfolders.len(),
                self.grid_menu.arranging.inside,
            );
            match &self.grid_menu.arranging.dates {
                Some(dates) => format!("{held} \u{b7} {dates}"),
                None => held,
            }
        };
        let heading = div()
            .id("folder-title")
            .role(Role::Heading)
            .aria_label(SharedString::from(name.clone()))
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::LIGHT)
            .font_family(crate::theme::LIGHT_FAMILY)
            .text_size(px(f32::from(title.size)))
            .line_height(px(f32::from(title.line_height)))
            .child(name);
        let controls = div()
            .flex()
            .items_center()
            .gap(px(theme::space(1)))
            .child(self.filter_field(cx))
            .child(self.title_button(
                "multi-select-toggle",
                "check_circle",
                if self.select_mode {
                    "Stop selecting"
                } else {
                    "Select"
                },
                self.select_mode,
                cx.listener(|this, _, _, cx| this.toggle_select_mode(cx)),
            ))
            .child(self.title_menu_button(TitleMenu::More, cx));
        let meta = div()
            .id("folder-holding")
            .text_size(px(f32::from(callout.size)))
            .text_color(theme.ink_muted)
            .child(holding);
        let side = div()
            .flex_none()
            .flex()
            .flex_col()
            .items_end()
            .child(controls)
            .child(meta);
        div()
            .id("title-row")
            .role(Role::Toolbar)
            .aria_label("Folder")
            .flex_none()
            .px(px(MARGIN))
            .pt(px(CAPTION_HEIGHT))
            .pb(px(theme::space(3)))
            .flex()
            .gap(px(theme::space(3)))
            .map(|row| {
                if narrow {
                    row.flex_col().child(heading).child(side)
                } else {
                    row.items_start()
                        .child(div().flex_1().min_w_0().child(heading))
                        .child(side)
                }
            })
            .window_control_area(gpui::WindowControlArea::Drag)
    }

    pub(crate) fn title_button(
        &self,
        id: &'static str,
        glyph: &'static str,
        label: &'static str,
        on: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = &self.theme;
        let target = f32::from(raw_core::transit_tokens::TRANSIT_TARGET);
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .size(px(target))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::radius("control")))
            .when(on, |button| button.bg(theme.selected))
            .hover(|button| button.bg(theme.raised))
            .cursor_pointer()
            // A window drag area underneath takes the press on Windows unless hidden.
            .occlude()
            .on_click(on_click)
            .child(icon(
                glyph,
                GLYPH,
                if on { theme.active } else { theme.ink },
            ))
    }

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

    fn title_menu_list(&self, menu: TitleMenu, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let rows = match menu {
            TitleMenu::More => self.folder_more_rows(cx),
            TitleMenu::Editor => self.editor_more_rows(cx),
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

    /// More over the folder: what the checked photos can do, Add's rows, Inspect, the view
    /// options, then the commands.
    fn folder_more_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let inspect = self.menu_row("Inspect", "", Some(self.inspecting()), cx, |this, _, cx| {
            this.toggle_inspect(cx)
        });
        let rule = div()
            .my(px(theme::space(0)))
            .h(px(1.0))
            .bg(self.theme.line)
            .into_any_element();
        self.selection_rows(cx)
            .into_iter()
            .chain(self.add_rows(cx))
            .chain(std::iter::once(inspect))
            .chain(self.view_rows(cx))
            .chain(std::iter::once(rule))
            .chain(self.more_rows(&MORE_SECTIONS, cx))
            .collect()
    }

    fn add_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let inside = self.folder.clone().map(|folder| {
            self.menu_row("New Folder", "", None, cx, move |this, window, cx| {
                this.ask_for_name(Kind::New, &folder, window, cx)
            })
        });
        std::iter::once(self.menu_row(
            "Add a Folder to Maple\u{2026}",
            "",
            None,
            cx,
            |this, window, cx| this.prompt_to_add_folder(window, cx),
        ))
        .chain(inside)
        .collect()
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
                let rows = commands::in_menu(menu).map(|command| {
                    let shown = command
                        .keys
                        .first()
                        .map(|key| key.shown())
                        .unwrap_or_default();
                    self.menu_row(command.label, shown, None, cx, move |_, window, cx| {
                        window.dispatch_action((command.action)(), cx)
                    })
                });
                rule.into_iter().chain(rows.collect::<Vec<_>>())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signpost_counts_photos_and_their_size() {
        assert_eq!(
            holding(20, 20, 995_000_000, 0, None),
            "20 photos \u{b7} 995 MB"
        );
        assert_eq!(
            holding(20, 7, 491_000_000, 2, None),
            "7 of 20 photos \u{b7} 491 MB"
        );
        assert_eq!(
            holding(1, 1, 2_400_000_000, 0, None),
            "1 photo \u{b7} 2.4 GB"
        );
        assert_eq!(holding(20, 0, 0, 0, None), "No match in 20 photos");
        assert_eq!(holding(3, 3, 4_200, 0, None), "3 photos \u{b7} 4 KB");
    }

    #[test]
    fn a_folder_of_folders_counts_its_folders() {
        assert_eq!(holding(0, 0, 0, 3, None), "3 folders");
        assert_eq!(holding(0, 0, 0, 1, None), "1 folder");
        assert_eq!(holding(0, 0, 0, 0, None), "");
        assert_eq!(
            holding(0, 0, 0, 3, Some(29)),
            "3 folders \u{b7} 29 photos inside"
        );
        assert_eq!(holding(0, 0, 0, 1, Some(0)), "1 folder");
    }

    #[test]
    fn more_holds_the_window_commands_and_leaves_photo_keys_to_the_photo() {
        let labels: Vec<_> = MORE_SECTIONS
            .into_iter()
            .flat_map(commands::in_menu)
            .map(|command| command.label)
            .collect();
        for expected in [
            "Open Folder\u{2026}",
            "Settings\u{2026}",
            "Undo",
            "Toggle Sidebar",
        ] {
            assert!(labels.contains(&expected), "{expected}");
        }
        assert!(!labels.contains(&"Pick"));
        assert!(!labels.contains(&"Zoom In"));
    }
}
