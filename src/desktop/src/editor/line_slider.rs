//! Transit's line slider: a hairline track filled in amber from the default to the value,
//! and the readout beside its name, amber once the value has moved.
use gpui::{div, prelude::*, px, relative, Div};
use maple_sidecar::controls::Control;

use crate::theme::{type_role, Theme};

pub(super) const TRACK_HEIGHT: f32 = 20.0;
pub(super) const THUMB: f32 = 18.0;
const TRACK_STRENGTH: f32 = 0.45;

/// The track with its thumb at `at` and its fill from `origin`, both 0 to 1.
pub(super) fn line_track(theme: &Theme, at: f32, origin: f32, keyed: bool) -> Div {
    let bar = |left: f32, width: f32| {
        div()
            .absolute()
            .top(px(TRACK_HEIGHT / 2.0 - 1.0))
            .left(relative(left))
            .w(relative(width))
            .h(px(2.0))
    };
    div()
        .relative()
        .h(px(TRACK_HEIGHT))
        .child(bar(0.0, 1.0).bg(theme.ink.opacity(TRACK_STRENGTH)))
        .child(bar(at.min(origin), (at - origin).abs()).bg(theme.changed))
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
        )
}

/// A slider's name with its value at the right.
pub(super) fn line_label(theme: &Theme, name: &'static str, value: String, changed: bool) -> Div {
    let figures = type_role("value");
    div()
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(f32::from(type_role("callout").size)))
        .child(name)
        .child(
            div()
                .font_family(figures.family)
                .text_size(px(f32::from(figures.size)))
                .text_color(if changed {
                    theme.changed
                } else {
                    theme.ink_muted
                })
                .child(value),
        )
}

/// `value` as its slider reads it: signed where the slider runs both ways, with its unit.
pub(super) fn readout(control: Control, value: f32) -> String {
    let unit = match control {
        Control::Exposure => " EV",
        Control::Temperature => " K",
        Control::PerspectiveRotate => "\u{b0}",
        Control::PerspectiveScale => "%",
        _ => "",
    };
    format!(
        "{}{unit}",
        signed(value, control.step(), control.spec().range.0 < 0.0)
    )
}

pub(super) fn signed(value: f32, step: f32, both_ways: bool) -> String {
    let decimals = match step {
        step if step >= 1.0 => 0,
        step if step >= 0.1 => 1,
        _ => 2,
    };
    let plain = format!("{value:.decimals$}");
    if plain.trim_start_matches('-').parse() == Ok(0.0) {
        format!("{:.decimals$}", 0.0)
    } else if both_ways && value > 0.0 {
        format!("+{plain}")
    } else {
        plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readouts_carry_their_sign_and_unit() {
        assert_eq!(readout(Control::Exposure, 0.35), "+0.35 EV");
        assert_eq!(readout(Control::Exposure, -0.001), "0.00 EV");
        assert_eq!(readout(Control::Shadows, 18.0), "+18");
        assert_eq!(readout(Control::Shadows, -18.0), "-18");
        assert_eq!(readout(Control::Temperature, 7050.0), "7050 K");
        assert_eq!(readout(Control::SharpenAmount, 40.0), "40");
        assert_eq!(readout(Control::PerspectiveRotate, -2.3), "-2.3\u{b0}");
        assert_eq!(readout(Control::PerspectiveScale, 110.0), "110%");
    }
}
