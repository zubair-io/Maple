//! The tone curve's split bar, as the Mac's ToneCurveSplitBar: a diamond for each of the
//! three points that divide the parametric regions, placed where its split falls on the
//! plot's input axis, so the diamonds line up with the plot above. Drag one to move its
//! split, double-click it to return it to its default.
use gpui::{
    accesskit::Role, canvas, div, point, prelude::*, px, relative, Bounds, Context, Hsla,
    MouseButton, MouseDownEvent, PathBuilder, Pixels, SharedString,
};
use maple_sidecar::controls::{Control, PARAMETRIC_SPLITS};
use raw_core::stages::tone_curves::parametric_axis_to_x;

use super::{curve::Held, curve_view::small_text};
use crate::app::Browser;

const SPLIT_TRACK: f32 = 20.0;
const DIAMOND: f32 = 7.0;
const DIAMOND_HIT: f32 = 18.0;

impl Browser {
    pub(super) fn split_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let editor = self.editor.as_ref();
        let splits = PARAMETRIC_SPLITS.map(|control| {
            editor
                .and_then(|editor| editor.value(control))
                .unwrap_or(control.spec().default_f32)
        });
        let held = editor.and_then(|editor| editor.curve.held);
        let places = editor.map(|editor| editor.curve.places.clone());
        let measure = canvas(
            move |bounds, _, _| {
                if let Some(places) = &places {
                    places.borrow_mut().splits = Some(bounds);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let handles = PARAMETRIC_SPLITS
            .iter()
            .zip(splits)
            .map(|(&control, value)| {
                let active = held == Some(Held::Split(control));
                let (fill, edge) = (if active { theme.active } else { theme.ink }, theme.active);
                div()
                    .id(SharedString::from(format!(
                        "editor-tone-curve-split-{}",
                        split_id(control)
                    )))
                    .role(Role::Slider)
                    .aria_label(control.label())
                    .aria_value(SharedString::from(format!("{value:.0}%")))
                    .aria_numeric_value(f64::from(value))
                    .aria_min_numeric_value(0.0)
                    .aria_max_numeric_value(100.0)
                    .absolute()
                    .top(px((SPLIT_TRACK - DIAMOND_HIT) / 2.0))
                    .left(relative(parametric_axis_to_x(value)))
                    .ml(px(-DIAMOND_HIT / 2.0))
                    .size(px(DIAMOND_HIT))
                    .cursor_ew_resize()
                    .child(diamond(fill, edge, if active { 1.5 } else { 1.0 }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.hold_split(control, event, cx)
                        }),
                    )
            });
        let moved = PARAMETRIC_SPLITS
            .iter()
            .zip(splits)
            .any(|(control, value)| value != control.spec().default_f32);
        let reset = moved.then(|| {
            div()
                .id("editor-tone-curve-reset-splits")
                .role(Role::Button)
                .aria_label("Reset splits")
                .cursor_pointer()
                .child(small_text(theme.ink_muted).child("Reset splits"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.reset_splits();
                        cx.notify();
                    }
                }))
        });
        let [shadow, midtone, highlight] = splits;
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .id("editor-tone-curve-splits")
                    .role(Role::Group)
                    .aria_label("Parametric splits")
                    .relative()
                    .h(px(SPLIT_TRACK))
                    .child(measure)
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(SPLIT_TRACK / 2.0 - 1.0))
                            .h(px(2.0))
                            .rounded_full()
                            .bg(theme.line),
                    )
                    .children(handles),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(small_text(theme.ink_muted).child(format!(
                        "Splits: {shadow:.0} / {midtone:.0} / {highlight:.0}"
                    )))
                    .children(reset),
            )
    }

    fn hold_split(&mut self, control: Control, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if event.click_count == 2 {
            editor.curve.held = None;
            editor.reset(control);
        } else {
            editor.curve.held = Some(Held::Split(control));
        }
        cx.notify();
    }
}

/// The Mac's identifier for a split handle.
fn split_id(control: Control) -> &'static str {
    match control {
        Control::ParametricShadowSplit => "shadow",
        Control::ParametricMidtoneSplit => "midtone",
        _ => "highlight",
    }
}

/// A split handle's diamond, centred in its hit area.
fn diamond(fill: Hsla, edge: Hsla, width: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let centre = bounds.center();
            let reach = px(DIAMOND / std::f32::consts::SQRT_2);
            let corners = [
                point(centre.x, centre.y - reach),
                point(centre.x + reach, centre.y),
                point(centre.x, centre.y + reach),
                point(centre.x - reach, centre.y),
            ];
            let mut shape = PathBuilder::fill();
            shape.add_polygon(&corners, true);
            let mut outline = PathBuilder::stroke(px(width));
            outline.add_polygon(&corners, true);
            if let (Ok(shape), Ok(outline)) = (shape.build(), outline.build()) {
                window.paint_path(shape, fill);
                window.paint_path(outline, edge);
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_handles_carry_the_macs_identifiers() {
        assert_eq!(
            PARAMETRIC_SPLITS.map(split_id),
            ["shadow", "midtone", "highlight"]
        );
    }
}
