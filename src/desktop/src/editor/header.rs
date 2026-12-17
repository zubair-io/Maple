//! The editor's floating header, as the Mac's PillHeader: Back, the title capsule with
//! the rendered frame's histogram (a click on it opens the scopes), and Before/After,
//! Auto, Presets, Undo, Redo and Export.
use gpui::{accesskit::Role, div, prelude::*, px, Context, SharedString};

use super::histogram::curves;
use crate::{
    app::Browser,
    icons::icon,
    preview::floating,
    theme::{editor, space},
};

const HEADER_HEIGHT: f32 = 44.0;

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
        let (auto, undo, redo) = (state.auto_available(), state.can_undo(), state.can_redo());
        let ready = state.session().is_some();
        let histogram = state.histogram.clone().map(|histogram| {
            div()
                .w_full()
                .max_w(px(editor("histogram_width")))
                .h(px(editor("histogram_height")))
                .child(curves(histogram, theme.histogram))
        });
        div()
            .absolute()
            .top(px(header_top()))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(editor("header_max_width")))
                    .px(px(20.0))
                    .flex()
                    .gap(px(space(2)))
                    .child(
                        floating(div().id("editor-done"), theme)
                            .role(Role::Button)
                            .aria_label("Done editing")
                            .size(px(HEADER_HEIGHT))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.leave_editor(window, cx);
                            }))
                            .child(icon("chevron_left", glyph, ink)),
                    )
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
                            .child(self.compare_button(HEADER_HEIGHT, cx))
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
                            .child(button("editor-presets", "Presets", "style", ready).when(
                                ready,
                                |button| {
                                    button.on_click(cx.listener(|this, _, window, cx| {
                                        this.show_presets(window, cx)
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
                            .child(button("editor-redo", "Redo", "redo", redo).when(
                                redo,
                                |button| {
                                    button
                                        .on_click(cx.listener(|this, _, _, cx| this.redo_edit(cx)))
                                },
                            ))
                            .child(button("editor-export", "Export", "ios_share", ready).when(
                                ready,
                                |button| {
                                    button.on_click(
                                        cx.listener(|this, _, _, cx| this.export_edited(cx)),
                                    )
                                },
                            )),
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
