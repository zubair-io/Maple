//! The bar along the foot of the Browse window in the Transit design: the sidebar toggle,
//! then the open folder underlined in maple.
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
                    .child(icon("dock_to_left", 18.0, theme.ink_muted))
                    .child("Nav"),
            )
            .children(here.map(|name| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::space(1)))
                    .min_w_0()
                    .child(icon("chevron_right", 14.0, theme.ink_muted))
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
}
