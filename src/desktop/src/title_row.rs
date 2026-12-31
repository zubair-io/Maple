//! The folder head of the Transit 5.4 design: the folder's name in big Light type, and on
//! its line the filter field, Select and More, with what the folder holds under them.
use gpui::{
    accesskit::Role, div, prelude::*, px, ClickEvent, Context, FontWeight, SharedString, Window,
};

use crate::{app::Browser, icons::icon, theme, title_menu::TitleMenu};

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
            .when(self.folder.is_some(), |controls| {
                controls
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
            })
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
}
