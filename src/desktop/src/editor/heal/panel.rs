//! The Heal tool's panel: the kind new spots take, the spot list and the selected spot's
//! size, feather and opacity.
use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, Div, FontWeight, MouseButton,
    SharedString, Stateful,
};
use raw_core::types::RetouchKind;

use super::{spot_name, SpotField};
use crate::{
    app::Browser,
    chrome::eyebrow,
    editor::{masks::Slide, panel::slider_inset},
    icons::icon,
    theme::{editor, radius, space},
};

const LABEL_SIZE: f32 = 12.0;
const NOTE_SIZE: f32 = 11.0;
const ROW_HEIGHT: f32 = 32.0;
const FIELDS: [SpotField; 3] = [SpotField::Size, SpotField::Feather, SpotField::Opacity];

impl Browser {
    pub(in crate::editor) fn open_heal_tool(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.open_heal();
            cx.notify();
        }
    }

    fn heal_kind_row(&self, kind: RetouchKind, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let choices =
            [(RetouchKind::Heal, "Heal"), (RetouchKind::Clone, "Clone")].map(|(choice, name)| {
                self.chip(
                    format!("editor-heal-kind-{name}"),
                    name,
                    name.to_string(),
                    (choice == kind, false),
                    (theme.active, LABEL_SIZE),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.set_spot_kind(choice);
                        cx.notify();
                    }
                }))
            });
        div()
            .px(px(slider_inset()))
            .py(px(space(1)))
            .flex()
            .gap(px(space(0)))
            .children(choices)
            .into_any_element()
    }

    fn heal_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let Some(state) = self.editor.as_ref() else {
            return Vec::new();
        };
        let selected = state.heal.selected;
        state
            .spots()
            .iter()
            .enumerate()
            .map(|(index, spot)| {
                let name = SharedString::from(spot_name(spot, index));
                let chosen = selected == Some(index);
                let remove = div()
                    .id(("editor-heal-delete", index))
                    .role(Role::Button)
                    .aria_label(format!("Delete {name}"))
                    .p(px(space(0)))
                    .rounded(px(radius("control")))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.line))
                    .child(icon("delete", 16.0, theme.ink_muted))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.delete_spot(index);
                            cx.notify();
                        }
                    }));
                div()
                    .id(("editor-heal-spot", index))
                    .role(Role::ListItem)
                    .aria_label(name.clone())
                    .aria_selected(chosen)
                    .mx(px(editor("panel_row_inset")))
                    .px(px(space(2)))
                    .h(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_between()
                    .rounded(px(radius("control")))
                    .text_size(px(LABEL_SIZE))
                    .cursor_pointer()
                    .when(chosen, |row| {
                        row.bg(theme.active.opacity(0.18))
                            .text_color(theme.active)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(name)
                    .child(remove)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.select_spot(index);
                            cx.notify();
                        }
                    }))
                    .into_any_element()
            })
            .collect()
    }

    pub(in crate::editor) fn heal_panel(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let state = self.editor.as_ref().filter(|editor| editor.healing())?;
        let theme = &self.theme;
        state.masks.forget_tracks();
        let header = div()
            .min_h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
            .px(px(editor("panel_row_inset")))
            .flex()
            .items_center()
            .text_size(px(NOTE_SIZE))
            .font_weight(FontWeight::BOLD)
            .text_color(theme.ink_muted)
            .child(eyebrow("Heal"));
        let note = div()
            .px(px(slider_inset()))
            .py(px(space(1)))
            .text_size(px(NOTE_SIZE))
            .text_color(theme.ink_muted)
            .child(if state.spots().is_empty() {
                "Click the photo to repair a spot, then drag to choose where it copies from."
            } else {
                "Drag a circle to move it. Click the photo to add another."
            });
        let sliders = FIELDS.into_iter().filter_map(|field| {
            Some(self.mask_slider(Slide::Spot(field), state.spot_value(field)?, cx))
        });
        let controls = div()
            .mt(px(space(1)))
            .border_t_1()
            .border_color(theme.line)
            .children(sliders.collect::<Vec<_>>());
        Some(
            div()
                .id("editor-heal")
                .role(Role::Group)
                .aria_label("Heal")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(px(space(1)))
                .child(header)
                .child(self.heal_kind_row(state.heal.kind, cx))
                .children(self.heal_rows(cx))
                .child(note)
                .child(controls),
        )
    }
}
