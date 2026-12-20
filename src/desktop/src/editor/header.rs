//! The editor's floating header in the Transit design: the capsule with the rendered
//! frame's histogram (a click on it opens the scopes), then Auto, Undo and More, with a
//! Close circle at the window's top right. More holds the rest of the editor's commands.
use gpui::{accesskit::Role, div, prelude::*, px, Context, SharedString};

use super::histogram::curves;
use crate::{
    app::Browser,
    icons::icon,
    preview::floating,
    theme::{editor, space},
    title_row::TitleMenu,
};

const HEADER_HEIGHT: f32 = 44.0;
/// Windows lays its caption buttons over the window's top right corner.
#[cfg(target_os = "windows")]
const CAPTION_CLEARANCE: f32 = crate::title_row::CAPTION_HEIGHT;
#[cfg(not(target_os = "windows"))]
const CAPTION_CLEARANCE: f32 = 0.0;

/// The header's distance from the window's top, in points.
fn header_top() -> f32 {
    space(1)
}

/// How far down the window the header reaches, in points.
#[cfg(test)]
pub(super) fn header_bottom() -> f32 {
    header_top() + HEADER_HEIGHT
}

impl Browser {
    pub(crate) fn editor_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let ink = theme.ink;
        let Some(state) = self.editor.as_ref() else {
            return div();
        };
        let glyph = editor("header_icon");
        let button = |id: &'static str, label: &'static str, name: &'static str, on: bool| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .size(px(HEADER_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .when(on, |button| button.cursor_pointer())
                .child(icon(
                    name,
                    glyph,
                    if on {
                        ink
                    } else {
                        theme.ink_muted.opacity(0.5)
                    },
                ))
        };
        let (auto, undo) = (state.auto_available(), state.can_undo());
        let histogram = state.histogram.clone().map(|histogram| {
            div()
                .w_full()
                .max_w(px(editor("histogram_width")))
                .h(px(editor("histogram_height")))
                .child(curves(histogram, theme.histogram))
        });
        let close = floating(div().id("editor-done"), theme)
            .role(Role::Button)
            .aria_label("Done editing")
            .absolute()
            .top(px(header_top() + CAPTION_CLEARANCE))
            .right(px(space(3)))
            .size(px(HEADER_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, window, cx| {
                this.leave_editor(window, cx);
            }))
            .child(icon("close", glyph, ink));
        div()
            .absolute()
            .top(px(header_top()))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(close)
            .child(
                div()
                    .w_full()
                    .max_w(px(editor("header_max_width")))
                    .px(px(20.0))
                    .flex()
                    .gap(px(space(2)))
                    .child(
                        floating(div().id("editor-histogram"), theme)
                            .role(Role::Button)
                            .aria_label(SharedString::from(format!(
                                "Histogram of {}. {} scopes",
                                state.photo.name,
                                if state.scopes_open { "Hide" } else { "Show" }
                            )))
                            .aria_expanded(state.scopes_open)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(editor) = this.editor.as_mut() {
                                    editor.toggle_scopes();
                                    cx.notify();
                                }
                            }))
                            .flex_1()
                            .min_w_0()
                            .h(px(HEADER_HEIGHT))
                            .px(px(space(2)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .children(histogram),
                    )
                    .child(
                        floating(div().id("editor-actions"), theme)
                            .h(px(HEADER_HEIGHT))
                            .px(px(space(0)))
                            .flex()
                            .flex_none()
                            .items_center()
                            .rounded_full()
                            .child(button("editor-auto", "Auto", "auto_fix_high", auto).when(
                                auto,
                                |button| {
                                    button.on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(editor) = this.editor.as_mut() {
                                            editor.start_auto();
                                            cx.notify();
                                        }
                                    }))
                                },
                            ))
                            .child(button("editor-undo", "Undo", "undo", undo).when(
                                undo,
                                |button| {
                                    button
                                        .on_click(cx.listener(|this, _, _, cx| this.undo_edit(cx)))
                                },
                            ))
                            .child(self.title_menu_button(TitleMenu::Editor, cx)),
                    ),
            )
    }

    pub(crate) fn undo_edit(&mut self, cx: &mut Context<Self>) {
        if self.editor.as_mut().is_some_and(|editor| editor.undo()) {
            cx.notify();
        }
    }

    pub(crate) fn redo_edit(&mut self, cx: &mut Context<Self>) {
        if self.editor.as_mut().is_some_and(|editor| editor.redo()) {
            cx.notify();
        }
    }
}
