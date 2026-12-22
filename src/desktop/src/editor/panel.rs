//! The adjustments panel of the Transit editor design: an "Adjust: light" heading naming
//! the group the tool dock selected and how many of its
//! sliders are edited, and its sliders. The sliders come from maple-sidecar's
//! `Control`, so every value, range and default is raw-core's adjustment schema. Drag a
//! slider to move it, double-click it to return it to its default. A screen reader sets or
//! steps a slider through its accessibility actions; each is one saved edit.
use gpui::{
    accesskit::{Action, ActionData, Live, Role},
    canvas, div,
    prelude::*,
    px, relative, AnyElement, Context, Div, FontWeight, MouseButton, MouseDownEvent,
    MouseMoveEvent, SharedString, Stateful, Window,
};
use maple_sidecar::controls::{Control, Group};

use super::{chrome::panel_left, group_name};
use crate::{
    app::Browser,
    chrome::hairline,
    theme::{editor, radius, space},
};

/// The Mac's minimum hit target, which its panel rows use as their height.
fn target() -> f32 {
    f32::from(raw_core::transit_tokens::TRANSIT_TARGET)
}

/// The value a screen reader's request moves `control` to from `value`, kept in range.
fn requested_value(
    control: Control,
    value: f32,
    action: Action,
    data: Option<&ActionData>,
) -> Option<f32> {
    let (min, max) = control.spec().range;
    let wanted = match (action, data) {
        (Action::SetValue, Some(ActionData::NumericValue(target))) => *target as f32,
        (Action::Increment, _) => value + control.step(),
        (Action::Decrement, _) => value - control.step(),
        _ => return None,
    };
    Some(wanted.clamp(min, max))
}

pub(super) const TRACK_HEIGHT: f32 = 20.0;
pub(super) const THUMB: f32 = 12.0;

/// A slider row's inset from the panel edge: the panel's own, plus the group body's.
pub(super) fn slider_inset() -> f32 {
    editor("panel_row_inset") + space(3)
}

pub(super) fn track_width() -> f32 {
    editor("panel_width") - 2.0 * slider_inset()
}

/// Where along the track `x` (window points) falls, 0 at its left end and 1 at its right.
pub fn track_fraction(x: f32, window_width: f32) -> f32 {
    let left = panel_left(window_width) + slider_inset();
    ((x - left) / track_width()).clamp(0.0, 1.0)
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
        let measured = self
            .editor
            .as_ref()
            .and_then(|editor| editor.grade.places.borrow().tracks.get(&control).copied());
        let width = self.editor_width(window);
        let fraction = measured.map_or_else(
            || track_fraction(x, width),
            |track| ((x - f32::from(track.origin.x)) / f32::from(track.size.width)).clamp(0.0, 1.0),
        );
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
        let dragging = self.editor.as_ref().and_then(|editor| editor.dragging);
        let grade_held = self.editor.as_ref().and_then(|editor| editor.grade.held);
        let curve_held = self.editor.as_ref().and_then(|editor| editor.curve.held);
        if dragging.is_none() && grade_held.is_none() && curve_held.is_none() {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.end_slider_drag(cx);
            return;
        }
        match (grade_held, curve_held, dragging) {
            (Some(held), _, _) => self.drag_grade(held, event.position, cx),
            (None, Some(held), _) => self.drag_curve_held(held, event.position, cx),
            (None, None, Some(control)) => {
                self.slide_to(control, f32::from(event.position.x), window, cx)
            }
            (None, None, None) => {}
        }
    }

    pub(crate) fn end_slider_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut().filter(|editor| {
            editor.dragging.is_some() || editor.grade.held.is_some() || editor.curve.held.is_some()
        }) {
            editor.dragging = None;
            editor.grade.held = None;
            editor.end_curve_gesture();
            cx.notify();
        }
    }

    pub(crate) fn editor_panel(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let panel = hairline(div().id("editor-adjustments"))
            .role(Role::Group)
            .aria_label("Adjustments")
            .occlude()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(radius("panel")))
            .bg(theme.editor_glass)
            .border_color(theme.line);
        let Some(state) = self.editor.as_ref() else {
            return panel;
        };
        // Each drawn slider records its track again, so the map holds what is on screen.
        state.grade.places.borrow_mut().tracks.clear();
        let row_inset = editor("panel_row_inset");
        let edited = state.edited_in(state.group);
        let film_on = state.film_look().is_some_and(|look| !look.is_empty());
        let rows = Control::ALL
            .iter()
            .filter(|control| control.group() == state.group)
            .filter(|control| **control != Control::FilmStrength || film_on)
            .flat_map(|&control| {
                let tools = match control {
                    Control::Exposure => self.profile_row(cx),
                    Control::Temperature => self.white_balance_row(cx),
                    _ => None,
                };
                let pad = match control {
                    Control::Tint => self.white_balance_pad(cx),
                    _ => None,
                };
                let kernel = match control {
                    Control::SharpenAmount => self.demosaic_row(cx),
                    Control::LensDistortion => self.lens_row(cx),
                    _ => None,
                };
                tools
                    .into_iter()
                    .chain(kernel)
                    .chain([self.slider(control, control.label().into(), cx)])
                    .chain(pad)
            })
            .collect::<Vec<_>>();
        let discard = state.close_failed.then(|| {
            div()
                .id("editor-discard")
                .role(Role::Button)
                .aria_label("Leave without saving")
                .min_h(px(target()))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_color(theme.ink)
                .child("Leave without saving")
                .on_click(cx.listener(|this, _, window, cx| this.discard_editor(window, cx)))
        });
        let error = state.error.clone().map(|error| {
            div()
                .id("editor-error")
                .role(Role::Status)
                .aria_live(Live::Polite)
                .aria_label(error.clone())
                .px(px(row_inset))
                .py(px(space(1)))
                .text_color(theme.error_text)
                .text_size(px(12.0))
                .child(error)
                .children(discard)
        });
        let heading_type = crate::theme::type_role("heading");
        let subject = if state.cropping() {
            "crop"
        } else if state.masks.open {
            "mask"
        } else if state.heal.open {
            "heal"
        } else {
            group_name(state.group)
        }
        .to_lowercase();
        let heading = div()
            .id("editor-panel-heading")
            .role(Role::Heading)
            .aria_label(format!("Adjust: {subject}"))
            .min_h(px(target()))
            .px(px(row_inset))
            .flex()
            .items_center()
            .gap(px(space(0)))
            .border_b_1()
            .border_color(theme.line)
            .text_size(px(f32::from(heading_type.size)))
            .child(div().font_weight(FontWeight::BOLD).child("Adjust:"))
            .child(div().flex_1().text_color(theme.ink_muted).child(subject))
            .when(edited > 0, |heading| {
                heading.child(
                    div()
                        .text_size(px(f32::from(crate::theme::type_role("label").size)))
                        .text_color(theme.active)
                        .child(format!("{edited} edited")),
                )
            });
        panel
            .child(heading)
            .child(
                match (
                    self.crop_toolbar(cx),
                    self.mask_panel(cx).or_else(|| self.heal_panel(cx)),
                ) {
                    (Some(toolbar), _) => div().id("editor-crop-controls").child(toolbar),
                    (None, Some(masks)) => masks,
                    (None, None) => div()
                        .id("editor-sliders")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .pb(px(space(1)))
                        .children(
                            (state.group == Group::Film)
                                .then(|| self.film_section(cx))
                                .flatten(),
                        )
                        .children(rows)
                        .children(
                            (state.group == Group::Color)
                                .then(|| self.hsl_section(cx))
                                .flatten(),
                        )
                        .children(
                            (state.group == Group::Effects)
                                .then(|| self.grade_section(cx))
                                .flatten(),
                        )
                        .children(
                            (state.group == Group::Light)
                                .then(|| self.curve_section(cx))
                                .flatten(),
                        ),
                },
            )
            .children(error)
    }

    fn screen_reader_actions(
        &self,
        row: Stateful<Div>,
        control: Control,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        [Action::SetValue, Action::Increment, Action::Decrement]
            .into_iter()
            .fold(row, |row, action| {
                let browser = cx.entity().downgrade();
                row.on_a11y_action(action, move |data, _, cx| {
                    let _ = browser.update(cx, |this, cx| {
                        let Some(editor) = this.editor.as_mut() else {
                            return;
                        };
                        let requested = editor
                            .value(control)
                            .and_then(|value| requested_value(control, value, action, data));
                        if let Some(value) = requested {
                            editor.keyed = Some(control);
                            editor.set(control, value);
                            editor.save();
                            cx.notify();
                        }
                    });
                })
            })
    }

    /// `name` is what a screen reader announces; HSL sliders add their band to it.
    pub(super) fn slider(
        &self,
        control: Control,
        name: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.slider_row(control, name, slider_inset(), cx)
    }

    /// A slider whose track fills the row less `inset` each side; drags read where
    /// the track was last drawn.
    pub(super) fn slider_row(
        &self,
        control: Control,
        name: SharedString,
        inset: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let Some(editor) = self.editor.as_ref() else {
            return div().into_any_element();
        };
        let value = editor.value(control).unwrap_or(control.spec().default_f32);
        let enabled = editor.enabled(control);
        let keyed = editor.keyed == Some(control);
        let (min, max) = control.spec().range;
        let at = fraction_of(control, value);
        let origin = fraction_of(control, control.spec().default_f32);
        let places = editor.grade.places.clone();
        let track = div()
            .relative()
            .h(px(TRACK_HEIGHT))
            .child(
                canvas(
                    move |bounds, _, _| {
                        places.borrow_mut().tracks.insert(control, bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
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
                    .left(relative(at.min(origin)))
                    .w(relative((at - origin).abs()))
                    .h(px(2.0))
                    .bg(theme.marker),
            )
            .child(
                div()
                    .absolute()
                    .top(px((TRACK_HEIGHT - THUMB) / 2.0))
                    .left(relative(at))
                    .ml(px(-THUMB / 2.0))
                    .size(px(THUMB))
                    .rounded_full()
                    .bg(theme.ink)
                    .when(keyed, |thumb| thumb.border_2().border_color(theme.marker)),
            );
        div()
            .id(super::curve_view::region_slider_id(control).map_or_else(
                || SharedString::from(format!("editor-slider-{}", control.name())),
                SharedString::from,
            ))
            .role(Role::Slider)
            .aria_label(name)
            .aria_numeric_value(f64::from(value))
            .aria_min_numeric_value(f64::from(min))
            .aria_max_numeric_value(f64::from(max))
            .aria_numeric_value_step(f64::from(control.step()))
            .px(px(inset))
            .py(px(space(1)))
            .when(!enabled, |row| row.opacity(0.4))
            .when(enabled, |row| self.screen_reader_actions(row, control, cx))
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
                            editor.keyed = Some(control);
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
    fn a_screen_reader_sets_and_steps_a_slider_within_its_range() {
        let (min, max) = Control::Exposure.spec().range;
        let set = |target| {
            requested_value(
                Control::Exposure,
                0.0,
                Action::SetValue,
                Some(&ActionData::NumericValue(target)),
            )
        };
        assert_eq!(set(0.75), Some(0.75));
        assert_eq!(set(f64::from(max) + 3.0), Some(max));
        let step = Control::Exposure.step();
        assert_eq!(
            requested_value(Control::Exposure, 0.0, Action::Increment, None),
            Some(step)
        );
        assert_eq!(
            requested_value(Control::Exposure, min, Action::Decrement, None),
            Some(min)
        );
        assert_eq!(
            requested_value(Control::Exposure, 0.0, Action::SetValue, None),
            None
        );
    }

    #[test]
    fn the_track_maps_the_panel_width_onto_the_control_range() {
        let window = 1440.0;
        let left = panel_left(window) + slider_inset();
        assert_eq!(track_fraction(left, window), 0.0);
        assert_eq!(track_fraction(left + track_width(), window), 1.0);
        assert_eq!(track_width(), 260.0, "the Mac's slider track");
        assert_eq!(track_fraction(0.0, window), 0.0);
        let (min, max) = Control::Exposure.spec().range;
        assert_eq!(value_at(Control::Exposure, 0.0), min);
        assert_eq!(value_at(Control::Exposure, 1.0), max);
        assert_eq!(fraction_of(Control::Exposure, max + 1.0), 1.0);
        assert_eq!(shown(Control::Exposure, 0.5), "0.50");
        assert_eq!(shown(Control::Contrast, 12.0), "12");
    }

    #[test]
    fn the_panel_offers_five_groups_with_their_sliders() {
        for group in super::super::GROUPS {
            assert!(Control::ALL.iter().any(|control| control.group() == group));
        }
    }
}
