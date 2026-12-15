//! The adjustments panel: the Light / Color / Effects / Detail tabs and the selected
//! group's sliders, built from maple-sidecar's `Control` so every value, range and
//! default comes from raw-core's adjustment schema. Drag a slider to move it,
//! double-click it to return it to its default.
use gpui::{
    accesskit::Role, div, prelude::*, px, AnyElement, Context, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, SharedString, Window,
};
use maple_sidecar::controls::Control;

use super::{group_name, view::PANEL_WIDTH, GROUPS};
use crate::{app::Browser, chrome::eyebrow};

const ROW_INSET: f32 = 14.0;
const TRACK_HEIGHT: f32 = 20.0;
const THUMB: f32 = 12.0;

/// Where along the track `x` (window points) falls, 0 at its left end and 1 at its right.
pub fn track_fraction(x: f32, window_width: f32) -> f32 {
    let left = window_width - PANEL_WIDTH + ROW_INSET;
    ((x - left) / (PANEL_WIDTH - 2.0 * ROW_INSET)).clamp(0.0, 1.0)
}

fn fraction_of(control: Control, value: f32) -> f32 {
    let (min, max) = control.spec().range;
    ((value - min) / (max - min)).clamp(0.0, 1.0)
}

fn value_at(control: Control, fraction: f32) -> f32 {
    let (min, max) = control.spec().range;
    min + fraction * (max - min)
}

fn shown(control: Control, value: f32) -> String {
    if control.step() < 1.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.0}")
    }
}

impl Browser {
    fn slide_to(&mut self, control: Control, x: f32, window: &Window, cx: &mut Context<Self>) {
        let fraction = track_fraction(x, f32::from(window.viewport_size().width));
        if let Some(editor) = self.editor.as_mut() {
            editor.set(control, value_at(control, fraction));
            cx.notify();
        }
    }

    pub(crate) fn drag_slider(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(control) = self.editor.as_ref().and_then(|editor| editor.dragging) else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.end_slider_drag(cx);
            return;
        }
        self.slide_to(control, f32::from(event.position.x), window, cx);
    }

    pub(crate) fn end_slider_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self
            .editor
            .as_mut()
            .filter(|editor| editor.dragging.is_some())
        {
            editor.dragging = None;
            editor.save();
            cx.notify();
        }
    }

    pub(crate) fn editor_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let Some(editor) = self.editor.as_ref() else {
            return div().id("editor-adjustments");
        };
        let tabs = GROUPS
            .iter()
            .map(|&group| {
                let selected = editor.group == group;
                div()
                    .id(SharedString::from(format!(
                        "editor-group-{}",
                        group_name(group)
                    )))
                    .role(Role::Tab)
                    .aria_label(group_name(group))
                    .aria_selected(selected)
                    .flex_1()
                    .h(px(44.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .text_color(if selected {
                        theme.marker
                    } else {
                        theme.ink_muted
                    })
                    .when(selected, |tab| tab.font_weight(FontWeight::SEMIBOLD))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.group = group;
                            cx.notify();
                        }
                    }))
                    .child(group_name(group))
                    .child(
                        div()
                            .w(px(36.0))
                            .h(px(1.5))
                            .when(selected, |rule| rule.bg(theme.marker)),
                    )
            })
            .collect::<Vec<_>>();
        let rows = Control::ALL
            .iter()
            .filter(|control| control.group() == editor.group)
            .map(|&control| self.slider(control, cx))
            .collect::<Vec<_>>();
        let error = editor.error.clone().map(|error| {
            div()
                .px(px(ROW_INSET))
                .py(px(8.0))
                .text_color(theme.error_text)
                .text_size(px(12.0))
                .child(error)
        });
        div()
            .id("editor-adjustments")
            .role(Role::Group)
            .aria_label("Adjustments")
            .w(px(PANEL_WIDTH))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.side)
            .border_l_1()
            .border_color(theme.line)
            .child(
                div()
                    .h(px(44.0))
                    .px(px(ROW_INSET))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.ink_muted)
                            .child(eyebrow("Adjustments")),
                    )
                    .child(
                        div()
                            .id("editor-reset")
                            .role(Role::Button)
                            .aria_label("Reset all adjustments")
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .text_color(theme.marker)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(editor) = this.editor.as_mut() {
                                    editor.reset_all();
                                    cx.notify();
                                }
                            }))
                            .child("Reset"),
                    ),
            )
            .child(
                div()
                    .id("editor-groups")
                    .role(Role::TabList)
                    .flex()
                    .border_b_1()
                    .border_color(theme.line)
                    .children(tabs),
            )
            .child(
                div()
                    .id("editor-sliders")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py(px(6.0))
                    .children(rows),
            )
            .children(error)
    }

    fn slider(&self, control: Control, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let Some(editor) = self.editor.as_ref() else {
            return div().into_any_element();
        };
        let value = editor.value(control).unwrap_or(control.spec().default_f32);
        let enabled = editor.enabled(control);
        let (min, max) = control.spec().range;
        let at = fraction_of(control, value);
        let origin = fraction_of(control, control.spec().default_f32);
        let track_width = PANEL_WIDTH - 2.0 * ROW_INSET;
        let fill_left = at.min(origin) * track_width;
        let fill_width = (at - origin).abs() * track_width;
        let track = div()
            .relative()
            .h(px(TRACK_HEIGHT))
            .child(
                div()
                    .absolute()
                    .top(px(TRACK_HEIGHT / 2.0 - 1.0))
                    .left_0()
                    .right_0()
                    .h(px(2.0))
                    .rounded_full()
                    .bg(theme.line),
            )
            .child(
                div()
                    .absolute()
                    .top(px(TRACK_HEIGHT / 2.0 - 1.0))
                    .left(px(fill_left))
                    .w(px(fill_width))
                    .h(px(2.0))
                    .bg(theme.marker),
            )
            .child(
                div()
                    .absolute()
                    .top(px((TRACK_HEIGHT - THUMB) / 2.0))
                    .left(px(at * track_width - THUMB / 2.0))
                    .size(px(THUMB))
                    .rounded_full()
                    .bg(theme.ink),
            );
        div()
            .id(SharedString::from(format!(
                "editor-slider-{}",
                control.name()
            )))
            .role(Role::Slider)
            .aria_label(control.label())
            .aria_numeric_value(f64::from(value))
            .aria_min_numeric_value(f64::from(min))
            .aria_max_numeric_value(f64::from(max))
            .aria_numeric_value_step(f64::from(control.step()))
            .px(px(ROW_INSET))
            .py(px(6.0))
            .when(!enabled, |row| row.opacity(0.4))
            .when(enabled, |row| {
                row.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        if event.click_count == 2 {
                            if let Some(editor) = this.editor.as_mut() {
                                editor.dragging = None;
                                editor.reset(control);
                                cx.notify();
                            }
                            return;
                        }
                        if let Some(editor) = this.editor.as_mut() {
                            editor.dragging = Some(control);
                        }
                        this.slide_to(control, f32::from(event.position.x), window, cx);
                    }),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(12.0))
                    .child(control.label())
                    .child(
                        div()
                            .text_color(theme.ink_muted)
                            .child(shown(control, value)),
                    ),
            )
            .child(track)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_track_maps_the_panel_width_onto_the_control_range() {
        let window = 1200.0;
        let left = window - PANEL_WIDTH + ROW_INSET;
        assert_eq!(track_fraction(left, window), 0.0);
        assert_eq!(track_fraction(window - ROW_INSET, window), 1.0);
        assert_eq!(track_fraction(0.0, window), 0.0);
        let (min, max) = Control::Exposure.spec().range;
        assert_eq!(value_at(Control::Exposure, 0.0), min);
        assert_eq!(value_at(Control::Exposure, 1.0), max);
        assert_eq!(fraction_of(Control::Exposure, max + 1.0), 1.0);
        assert_eq!(shown(Control::Exposure, 0.5), "0.50");
        assert_eq!(shown(Control::Contrast, 12.0), "12");
    }

    #[test]
    fn the_panel_offers_four_groups_with_their_sliders() {
        for group in super::GROUPS {
            assert!(Control::ALL.iter().any(|control| control.group() == group));
        }
        assert!(!super::GROUPS.contains(&maple_sidecar::controls::Group::Film));
    }
}
