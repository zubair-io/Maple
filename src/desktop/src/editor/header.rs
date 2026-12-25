//! The editor's floating header in the Transit design: one capsule with the rendered
//! frame's histogram (a click on it opens the scopes), Auto, Undo, Before and More, and a
//! Close circle at the window's top right. More holds the rest of the editor's commands.
use gpui::{accesskit::Role, div, prelude::*, px, Context, SharedString};

use super::histogram::curves;
use crate::{
    app::Browser,
    icons::icon,
    preview::floating,
    theme::{space, type_role},
    title_menu::TitleMenu,
};

const HEADER_HEIGHT: f32 = 48.0;
const GLYPH: f32 = 18.0;
const HISTOGRAM: (f32, f32) = (76.0, 28.0);
/// Windows lays its caption buttons over the window's top right corner.
#[cfg(target_os = "windows")]
const CAPTION_CLEARANCE: f32 = crate::title_row::CAPTION_HEIGHT;
#[cfg(not(target_os = "windows"))]
const CAPTION_CLEARANCE: f32 = 0.0;

/// The header's distance from the window's top, in points.
fn header_top() -> f32 {
    space(3)
}

/// How far down the window the header reaches, in points.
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
        // A slider being dragged leaves only the histogram of the header.
        let quiet = state.dragged_row().is_some();
        let button = |id: &'static str, label: &'static str, name: &'static str, on: bool| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .size(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
                .flex()
                .items_center()
                .justify_center()
                .when(on, |button| button.cursor_pointer())
                .child(icon(
                    name,
                    GLYPH,
                    if on {
                        ink
                    } else {
                        theme.ink_muted.opacity(0.5)
                    },
                ))
        };
        let (auto, undo) = (state.auto_available(), state.can_undo());
        let histogram = state
            .histogram
            .clone()
            .map(|histogram| div().size_full().child(curves(histogram, theme.histogram)));
        let original = state.showing_original();
        let before = div()
            .id("editor-before")
            .role(Role::Button)
            .aria_label("Before")
            .aria_keyshortcuts("B")
            .aria_selected(original)
            .h(px(f32::from(raw_core::transit_tokens::TRANSIT_TARGET)))
            .px(px(space(2)))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(px(f32::from(type_role("callout").size)))
            .text_color(if original { theme.changed } else { ink })
            .on_click(cx.listener(|this, _, _, cx| {
                this.compare(true, cx);
                this.compare(false, cx);
            }))
            .child("Before");
        let close = floating(div().id("editor-done"), theme)
            .role(Role::Button)
            .aria_label("Done editing")
            .absolute()
            .top(px(CAPTION_CLEARANCE))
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
            .child(icon("close", GLYPH, ink));
        div()
            .absolute()
            .top(px(header_top()))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .when(!quiet, |header| header.child(close))
            .child(
                floating(div().id("editor-actions"), theme)
                    .h(px(HEADER_HEIGHT))
                    .px(px(2.0))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .when(quiet, |capsule| {
                        capsule
                            .bg(gpui::transparent_black())
                            .border_color(gpui::transparent_black())
                    })
                    .child(
                        div()
                            .id("editor-histogram")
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
                            .w(px(HISTOGRAM.0))
                            .h(px(HISTOGRAM.1))
                            .ml(px(14.0))
                            .mr(px(space(1)))
                            .children(histogram),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .when(quiet, |buttons| buttons.invisible())
                            .child(button("editor-auto", "Auto", "auto_wand", auto).when(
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
                            .child(button("editor-undo", "Undo", "undo_loop", undo).when(
                                undo,
                                |button| {
                                    button
                                        .on_click(cx.listener(|this, _, _, cx| this.undo_edit(cx)))
                                },
                            ))
                            .child(before)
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
