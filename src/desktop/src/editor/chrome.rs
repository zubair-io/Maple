//! The editor's right-hand controls, as the Mac editor floats them over the canvas: the
//! 320-wide adjustments panel and, beside it, the 64-wide tool dock whose Light, Color,
//! Effects and Detail entries switch the panel's group. Every size is an Airport token.
use gpui::{accesskit::Role, div, prelude::*, px, Context, FontWeight, SharedString};
use maple_sidecar::controls::Group;

use super::{group_name, GROUPS};
use crate::{
    app::Browser,
    chrome::hairline,
    icons::icon,
    theme::{editor, radius, space},
};

/// How far the controls reach in from the window's right edge.
pub(crate) fn controls_width() -> f32 {
    editor("chrome_inset") + editor("dock_width") + editor("chrome_gap") + editor("panel_width")
}

/// The panel's left edge, in window points.
pub(crate) fn panel_left(window_width: f32) -> f32 {
    window_width - controls_width()
}

fn dock_glyph(group: Group) -> &'static str {
    match group {
        Group::Light | Group::Curve => "light_mode",
        Group::Color | Group::Hsl => "palette",
        Group::Effects | Group::Grade => "auto_awesome",
        Group::Detail | Group::Film => "camera",
        Group::Lens => "photo_camera",
    }
}

impl Browser {
    /// The panel and the dock, pinned to the canvas's right side.
    pub(crate) fn editor_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let inset = editor("chrome_inset");
        let panel = self
            .editor_panel(cx)
            .absolute()
            .top(px(editor("chrome_top")))
            .bottom(px(inset))
            .right(px(inset + editor("dock_width") + editor("chrome_gap")))
            .w(px(editor("panel_width")));
        let dock = div()
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(inset))
            .flex()
            .items_center()
            .child(self.tool_dock(cx));
        div().absolute().inset_0().child(panel).child(dock)
    }

    fn tool_dock(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let Some(editor_state) = self.editor.as_ref() else {
            return div().id("editor-tools");
        };
        let cropping = editor_state.cropping();
        let masking = editor_state.masking();
        let healing = editor_state.healing();
        let item =
            |id: SharedString, label: &'static str, glyph, selected: bool, modified: bool| {
                let accent = theme.active;
                let circle = hairline(div())
                    .relative()
                    .size(px(editor("dock_item_circle")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(if selected {
                        accent.opacity(0.18)
                    } else {
                        theme.raised
                    })
                    .border_color(if selected { accent } else { theme.line })
                    .child(icon(
                        glyph,
                        editor("dock_icon"),
                        if selected { accent } else { theme.ink },
                    ))
                    .when(modified, |circle| {
                        circle.child(
                            div()
                                .absolute()
                                .top(px(1.0))
                                .right(px(1.0))
                                .size(px(editor("modified_dot")))
                                .rounded_full()
                                .bg(accent),
                        )
                    });
                div()
                    .id(id)
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(selected)
                    .w(px(editor("dock_item_width")))
                    .flex_none()
                    .py(px(space(0)))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space(0)))
                    .cursor_pointer()
                    .text_size(px(editor("dock_label")))
                    .text_color(if selected { accent } else { theme.ink_muted })
                    .when(selected, |item| item.font_weight(FontWeight::SEMIBOLD))
                    .child(circle)
                    .child(label)
            };
        let lens = editor_state.lens_corrections().then_some(Group::Lens);
        let items = GROUPS.into_iter().chain(lens).map(|group| {
            item(
                SharedString::from(format!("editor-tool-{}", group_name(group))),
                group_name(group),
                dock_glyph(group),
                !cropping && !masking && !healing && editor_state.group == group,
                editor_state.edited_in(group) > 0,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.close_crop();
                    editor.close_masks();
                    editor.close_heal();
                    editor.group = group;
                    editor.keyed = None;
                    cx.notify();
                }
            }))
        });
        let crop = item(
            "editor-dock-tool-crop".into(),
            "Crop",
            "crop",
            cropping,
            editor_state.can_reset_crop(),
        )
        .on_click(cx.listener(|this, _, _, cx| this.open_crop_tool(cx)));
        let mask = item(
            "editor-dock-tool-mask".into(),
            "Mask",
            "gradient",
            masking,
            !editor_state.mask_layers().is_empty(),
        )
        .on_click(cx.listener(|this, _, _, cx| this.open_mask_tool(cx)));
        let heal = editor_state.can_heal().then(|| {
            item(
                "editor-dock-tool-heal".into(),
                "Heal",
                "healing",
                healing,
                !editor_state.spots().is_empty(),
            )
            .on_click(cx.listener(|this, _, _, cx| this.open_heal_tool(cx)))
        });
        let divider = div()
            .my(px(space(0)))
            .w(px(editor("dock_divider")))
            .h(px(1.0))
            .bg(theme.line);
        hairline(div().id("editor-tools"))
            .role(Role::TabList)
            .aria_label("Tools")
            .occlude()
            .w(px(editor("dock_width")))
            .max_h(px(editor("dock_max_height")))
            .overflow_y_scroll()
            .py(px(editor("dock_padding")))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(space(0)))
            .rounded(px(radius("panel")))
            .bg(theme.editor_glass)
            .border_color(theme.line)
            .children(items)
            .child(divider)
            .child(crop)
            .child(mask)
            .children(heal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_controls_leave_the_canvas_what_the_mac_does() {
        assert_eq!(controls_width(), 12.0 + 64.0 + 12.0 + 320.0);
        assert_eq!(panel_left(1440.0), 1032.0);
    }
}
