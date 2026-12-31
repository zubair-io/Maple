//! The adjustments panel of the Transit editor design: the open tool's name with a chevron
//! that folds the panel away, and its sliders. The sliders come from maple-sidecar's
//! `Control`, so every value, range and default is raw-core's adjustment schema. Drag a
//! slider to move it, which leaves only that slider over the photo until release;
//! double-click it to return it to its default. A screen reader sets or steps a slider
//! through its accessibility actions; each is one saved edit.
use gpui::{
    accesskit::{Action, ActionData, Live, Role},
    canvas, div,
    prelude::*,
    px, AnyElement, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, SharedString,
    Stateful,
};
use maple_sidecar::controls::{Control, Group};
use transit_gpui::scroll_area;

use super::{
    chrome::{floating_plate, PANEL_WIDTH},
    group_name,
    line_slider::{line_label, line_track, readout},
    Editor,
};
use crate::{app::Browser, icons::icon, theme::space};

/// A slider row's inset from the panel edge.
const ROW_INSET: f32 = 18.0;
const HEADING_SIZE: f32 = 18.0;
pub(super) const ROW_PADDING: f32 = 5.0;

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

pub(super) fn slider_inset() -> f32 {
    ROW_INSET
}

pub(super) fn track_width() -> f32 {
    PANEL_WIDTH - 2.0 * ROW_INSET
}

fn fraction_of(control: Control, value: f32) -> f32 {
    let (min, max) = control.spec().range;
    ((value - min) / (max - min)).clamp(0.0, 1.0)
}

fn value_at(control: Control, fraction: f32) -> f32 {
    let (min, max) = control.spec().range;
    min + fraction * (max - min)
}

impl Editor {
    /// The panel's own slider a drag holds, which is then all that shows over the photo.
    pub(super) fn dragged_row(&self) -> Option<Control> {
        self.dragging
            .filter(|control| control.group() == self.group && self.group != Group::Curve)
    }

    /// Hides the panel, and takes the arrow keys from every slider on it.
    pub(super) fn fold(&mut self) {
        self.folded = true;
        self.keyed = None;
        self.masks.keyed = None;
        self.grade.places.borrow_mut().tracks.clear();
        self.masks.forget_tracks();
    }

    pub(super) fn tool_name(&self) -> &'static str {
        if self.cropping() {
            "Crop"
        } else if self.masks.open {
            "Mask"
        } else if self.heal.open {
            "Heal"
        } else {
            group_name(self.group)
        }
    }
}

impl Browser {
    /// Moves `control` to where `x` (window points) falls on its track as last drawn.
    fn slide_to(&mut self, control: Control, x: f32, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let Some(track) = editor.grade.places.borrow().tracks.get(&control).copied() else {
            return;
        };
        let fraction = (x - f32::from(track.origin.x)) / f32::from(track.size.width);
        editor.set(control, value_at(control, fraction.clamp(0.0, 1.0)));
        cx.notify();
    }

    pub(crate) fn drag_slider(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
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
            (None, None, Some(control)) => self.slide_to(control, f32::from(event.position.x), cx),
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
        let panel = div()
            .id("editor-adjustments")
            .role(Role::Group)
            .aria_label("Adjustments")
            .occlude()
            .flex()
            .flex_col()
            .overflow_hidden();
        let Some(state) = self.editor.as_ref() else {
            return panel;
        };
        // Each drawn slider records its track again, so the map holds what is on screen.
        state.grade.places.borrow_mut().tracks.clear();
        let dragged = state.dragged_row();
        let quiet = dragged.is_some();
        let hushed = |element: Div| element.when(quiet, |element| element.opacity(0.0));
        let film_on = state.film_look().is_some_and(|look| !look.is_empty());
        let rows = Control::ALL
            .iter()
            .filter(|control| control.group() == state.group && state.group != Group::Curve)
            .filter(|control| **control != Control::FilmStrength || film_on)
            .flat_map(|&control| {
                let tools = match control {
                    Control::Temperature => [self.profile_row(cx), self.white_balance_row(cx)],
                    _ => [None, None],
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
                let held = dragged == Some(control);
                let slider = div()
                    .when(quiet && !held, |row| row.opacity(0.0))
                    .when(held, |row| {
                        row.bg(theme.side.opacity(0.92)).rounded(px(5.0))
                    })
                    .child(self.slider(control, control.label().into(), cx));
                tools
                    .into_iter()
                    .flatten()
                    .chain(kernel)
                    .map(|tool| hushed(div()).child(tool))
                    .chain([slider])
                    .chain(pad.map(|pad| hushed(div()).child(pad)))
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
                .px(px(ROW_INSET))
                .py(px(space(1)))
                .text_color(theme.error_text)
                .text_size(px(12.0))
                .child(error)
                .children(discard)
        });
        let name = state.tool_name();
        let heading = div()
            .flex_none()
            .min_h(px(target()))
            .pl(px(ROW_INSET))
            .flex()
            .items_center()
            .text_size(px(HEADING_SIZE))
            .child(
                div()
                    .id("editor-panel-heading")
                    .role(Role::Heading)
                    .aria_label(name)
                    .flex_1()
                    .child(name),
            )
            .child(
                div()
                    .id("editor-panel-fold")
                    .role(Role::Button)
                    .aria_label("Hide adjustments")
                    .size(px(target()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.fold_panel(cx)))
                    .child(icon("expand_more", 18.0, theme.ink)),
            );
        panel
            .when(!quiet, |panel| floating_plate(panel, theme))
            .child(hushed(heading))
            .child(
                match (
                    self.crop_toolbar(cx),
                    self.mask_panel(cx).or_else(|| self.heal_panel(cx)),
                ) {
                    (Some(toolbar), _) => div()
                        .id("editor-crop-controls")
                        .child(toolbar)
                        .into_any_element(),
                    (None, Some(masks)) => scroll_area(masks).into_any_element(),
                    (None, None) => scroll_area(
                        div()
                            .id("editor-sliders")
                            .flex_1()
                            .min_h_0()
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
                                    .flatten()
                                    .map(|section| hushed(div()).child(section)),
                            )
                            .children(
                                (state.group == Group::Effects)
                                    .then(|| self.grade_section(cx))
                                    .flatten()
                                    .map(|section| hushed(div()).child(section)),
                            )
                            .children(
                                (state.group == Group::Curve)
                                    .then(|| self.curve_section(cx))
                                    .flatten(),
                            ),
                    )
                    .into_any_element(),
                },
            )
            .children(error)
    }

    pub(super) fn fold_panel(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.fold();
            cx.notify();
        }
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
        let track = line_track(theme, at, origin, keyed).child(
            canvas(
                move |bounds, _, _| {
                    places.borrow_mut().tracks.insert(control, bounds);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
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
            .aria_enabled(enabled)
            .px(px(inset))
            .py(px(ROW_PADDING))
            .when(!enabled, |row| row.opacity(0.4))
            .when(enabled, |row| self.screen_reader_actions(row, control, cx))
            .when(enabled, |row| {
                row.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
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
                        this.slide_to(control, f32::from(event.position.x), cx);
                    }),
                )
            })
            .child(line_label(
                theme,
                control.label(),
                readout(control, value),
                value != control.spec().default_f32,
            ))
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
    fn a_track_maps_onto_the_control_range() {
        assert_eq!(track_width(), 262.0, "Transit's slider track");
        let (min, max) = Control::Exposure.spec().range;
        assert_eq!(value_at(Control::Exposure, 0.0), min);
        assert_eq!(value_at(Control::Exposure, 1.0), max);
        assert_eq!(fraction_of(Control::Exposure, max + 1.0), 1.0);
    }

    #[test]
    fn the_rail_offers_four_groups_with_their_sliders() {
        for group in super::super::GROUPS {
            assert!(Control::ALL.iter().any(|control| control.group() == group));
        }
    }
}
