//! The path line along the foot of the Browse window in the Transit design: the camera
//! and "Photos", which shows or hides the folder tree, then the folders down to the open
//! one, which is underlined in maple.
use std::path::{Path, PathBuf};

use gpui::{accesskit::Role, div, prelude::*, px, Context, SharedString};

use crate::{app::Browser, icons::icon, theme};

const HEIGHT: f32 = 56.0;
const UNDERLINE: f32 = 2.0;

impl Browser {
    pub(crate) fn breadcrumb_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let callout = theme::type_role("callout");
        let toggle = if self.sidebar_visible {
            "Hide sidebar"
        } else {
            "Show sidebar"
        };
        let here = self.folder.as_deref().map(crate::folder_menu::name_of);
        let above = self
            .folder
            .as_deref()
            .map(|folder| self.folders_above(folder))
            .unwrap_or_default();
        let below_top = !above.is_empty();
        let chosen = self.inspected();
        let inspected = match (self.inspecting(), chosen.as_slice()) {
            (false, _) | (true, []) => None,
            (true, [one]) => self.photos.get(*one).map(|photo| photo.name.clone()),
            (true, several) => Some(format!("{} photos", several.len())),
        };
        div()
            .id("breadcrumb-bar")
            .role(Role::Navigation)
            .aria_label("Where you are")
            .flex_none()
            .h(px(HEIGHT))
            .px(px(theme::space(3)))
            .flex()
            .items_center()
            .gap(px(theme::space(1)))
            .bg(theme.base)
            .border_t_1()
            .border_color(theme.line)
            .text_size(px(f32::from(callout.size)))
            .child(
                div()
                    .id("sidebar-toggle")
                    .role(Role::Button)
                    .aria_label(toggle)
                    .aria_expanded(self.sidebar_visible)
                    .h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
                    .flex()
                    .items_center()
                    .gap(px(theme::space(1)))
                    .text_color(theme.ink_muted)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
                    .child(icon("photo_camera", 18.0, theme.ink_muted))
                    .when(here.is_none(), |toggle| toggle.child("Photos")),
            )
            .children(above.into_iter().enumerate().map(|(depth, folder)| {
                let name = crate::folder_menu::name_of(&folder);
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::space(1)))
                    .min_w_0()
                    .text_color(theme.ink_muted)
                    .when(depth > 0, |crumb| {
                        crumb.child(icon("chevron_right", 14.0, theme.ink_muted))
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!(
                                "breadcrumb:{}",
                                folder.display()
                            )))
                            .role(Role::Link)
                            .aria_label(SharedString::from(name.clone()))
                            .truncate()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open(&folder, window, cx)
                            }))
                            .child(name),
                    )
            }))
            .children(here.map(|name| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::space(1)))
                    .min_w_0()
                    .when(below_top, |crumb| {
                        crumb.child(icon("chevron_right", 14.0, theme.ink_muted))
                    })
                    .child(
                        div()
                            .id("breadcrumb-here")
                            .aria_label(SharedString::from(name.clone()))
                            .h(px(HEIGHT))
                            .flex()
                            .items_center()
                            .truncate()
                            .font_weight(gpui::FontWeight::BOLD)
                            .border_b(px(UNDERLINE))
                            .border_color(theme.marker)
                            .child(name),
                    )
            }))
            .children(inspected.map(|name| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::space(1)))
                    .text_color(theme.ink_muted)
                    .child(icon("chevron_right", 14.0, theme.ink_muted))
                    .child(name)
            }))
    }

    /// The folders between the saved folder holding `folder` and `folder` itself, from
    /// the top down, the saved folder included.
    fn folders_above(&self, folder: &Path) -> Vec<PathBuf> {
        let Some(root) = self.tree.root_of(folder) else {
            return Vec::new();
        };
        let upward: Vec<PathBuf> = folder
            .ancestors()
            .skip(1)
            .take_while(|parent| parent.starts_with(&root))
            .map(Path::to_path_buf)
            .collect();
        upward.into_iter().rev().collect()
    }
}
