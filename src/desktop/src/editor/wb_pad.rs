//! The white balance pad, as the Mac's `WhiteBalancePad`: temperature runs left to right
//! (cool to warm) and tint bottom to top (green to magenta). A press anywhere puts the
//! pair there through the path the two sliders use, and one drag is one undo step.
use gpui::{
    accesskit::Role, canvas, div, linear_color_stop, linear_gradient, point, prelude::*, px,
    relative, rgb, AnyElement, Bounds, BoxShadow, Context, Hsla, MouseButton, MouseDownEvent,
    Pixels, Point, SharedString,
};
use maple_sidecar::controls::Control;
use raw_core::ui_slider_gradients::SLIDER_GRADIENTS;

use super::{grade::Held, panel::slider_inset, Editor};
use crate::{
    app::Browser,
    theme::{radius, space},
};

const HEIGHT: f32 = 96.0;
const PUCK: f32 = 14.0;
const MAGENTA_WASH: f32 = 0.4;
const GREEN_WASH: f32 = 0.35;

fn ends(name: &str) -> Option<(Hsla, Hsla)> {
    let stops = SLIDER_GRADIENTS
        .iter()
        .find(|gradient| gradient.name == name)?
        .stops;
    Some((rgb(stops.first()?.1).into(), rgb(stops.last()?.1).into()))
}

/// The whole value at `fraction` of the way from `control`'s least to its most.
fn value_at(control: Control, fraction: f32) -> f32 {
    let (min, max) = control.spec().range;
    (min + fraction.clamp(0.0, 1.0) * (max - min)).round()
}

/// Where a value sits between the control's ends; one outside stays on the nearest edge.
fn fraction_of(control: Control, value: f32) -> f32 {
    let (min, max) = control.spec().range;
    ((value - min) / (max - min)).clamp(0.0, 1.0)
}

/// The temperature and tint under `position` on a pad drawn at `bounds`.
fn pair_at(bounds: Bounds<Pixels>, position: Point<Pixels>) -> (f32, f32) {
    let across = f32::from(position.x - bounds.origin.x) / f32::from(bounds.size.width);
    let down = f32::from(position.y - bounds.origin.y) / f32::from(bounds.size.height);
    (
        value_at(Control::Temperature, across),
        value_at(Control::Tint, 1.0 - down),
    )
}

impl Editor {
    pub(super) fn drag_pad(&mut self, bounds: Bounds<Pixels>, position: Point<Pixels>) {
        let (temperature, tint) = pair_at(bounds, position);
        self.set(Control::Temperature, temperature);
        self.set(Control::Tint, tint);
    }
}

impl Browser {
    fn hold_pad(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        editor.grade.held = Some(Held::Pad);
        self.drag_grade(Held::Pad, event.position, cx);
    }

    /// The pad under the Tint slider, for a photo that carries a camera white balance.
    pub(super) fn white_balance_pad(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.editor.as_ref().filter(|it| it.white_balance_tools())?;
        let temperature = state.value(Control::Temperature)?;
        let tint = state.value(Control::Tint)?;
        let (cool, warm) = ends("temp")?;
        let (green, magenta) = ends("tint")?;
        let free = !state.auto_running && !state.showing_original();
        let places = state.grade.places.clone();
        let wash = |from: Hsla, to: Hsla| {
            div().w_full().h(relative(0.5)).bg(linear_gradient(
                180.0,
                linear_color_stop(from, 0.0),
                linear_color_stop(to, 1.0),
            ))
        };
        let pad = div()
            .id("editor-wb-pad")
            .role(Role::Slider)
            .aria_label("White balance pad")
            .aria_value(SharedString::from(format!(
                "Temperature {temperature:.0} K, tint {tint:+.0}"
            )))
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .rounded(px(radius("control")))
            .overflow_hidden()
            .bg(linear_gradient(
                90.0,
                linear_color_stop(cool, 0.0),
                linear_color_stop(warm, 1.0),
            ))
            .when(!free, |pad| pad.opacity(0.5))
            .child(wash(magenta.opacity(MAGENTA_WASH), magenta.opacity(0.0)))
            .child(wash(green.opacity(0.0), green.opacity(GREEN_WASH)))
            .child(
                canvas(
                    move |bounds, _, _| places.borrow_mut().pad = Some(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(fraction_of(Control::Temperature, temperature)))
                    .top(relative(1.0 - fraction_of(Control::Tint, tint)))
                    .ml(px(-PUCK / 2.0))
                    .mt(px(-PUCK / 2.0))
                    .size(px(PUCK))
                    .rounded_full()
                    .border(px(2.0))
                    .border_color(gpui::white())
                    .shadow(vec![BoxShadow {
                        color: gpui::black().opacity(0.45),
                        offset: point(px(0.0), px(0.5)),
                        blur_radius: px(1.5),
                        spread_radius: px(0.0),
                        inset: false,
                    }]),
            )
            .when(free, |pad| {
                pad.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| this.hold_pad(event, cx)),
                )
            });
        Some(
            div()
                .px(px(slider_inset()))
                .pb(px(space(2)))
                .child(pad)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn the_pad_reads_cool_to_warm_across_and_green_to_magenta_upward() {
        let bounds = Bounds::new(point(px(100.0), px(50.0)), size(px(200.0), px(100.0)));
        let (coolest, warmest) = Control::Temperature.spec().range;
        let (greenest, pinkest) = Control::Tint.spec().range;
        let corner = pair_at(bounds, point(px(100.0), px(150.0)));
        assert_eq!(corner, (coolest, greenest));
        let beyond = pair_at(bounds, point(px(900.0), px(-40.0)));
        assert_eq!(beyond, (warmest, pinkest));
        let (middle, level) = pair_at(bounds, point(px(200.0), px(100.0)));
        assert_eq!(middle, ((coolest + warmest) / 2.0).round());
        assert_eq!(level, ((greenest + pinkest) / 2.0).round());
    }

    #[test]
    fn a_stored_value_outside_the_range_sits_on_the_edge() {
        let (_, warmest) = Control::Temperature.spec().range;
        let (greenest, _) = Control::Tint.spec().range;
        assert_eq!(fraction_of(Control::Temperature, warmest + 5000.0), 1.0);
        assert_eq!(fraction_of(Control::Tint, greenest), 0.0);
    }

    #[test]
    fn both_tracks_have_their_end_colours() {
        assert!(ends("temp").is_some() && ends("tint").is_some());
    }
}
