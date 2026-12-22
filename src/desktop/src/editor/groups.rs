//! The panel's groups, which controls each shows, and how a slider value lands on its step.
use maple_sidecar::controls::{Control, Group};

pub const GROUPS: [Group; 5] = [
    Group::Light,
    Group::Color,
    Group::Effects,
    Group::Detail,
    Group::Film,
];

/// Color holds the HSL mixer, Effects the colour grading and Light the tone curve, so their
/// edits count there.
pub fn in_group(control: Control, group: Group) -> bool {
    control.group() == group
        || matches!(
            (group, control.group()),
            (Group::Color, Group::Hsl)
                | (Group::Effects, Group::Grade)
                | (Group::Light, Group::Curve)
        )
}

pub fn group_name(group: Group) -> &'static str {
    match group {
        Group::Light => "Light",
        Group::Color => "Color",
        Group::Effects => "Effects",
        Group::Detail => "Detail",
        Group::Film => "Film",
        Group::Hsl => "HSL",
        Group::Grade => "Color Grading",
        Group::Curve => "Tone Curve",
        Group::Lens => "Lens",
    }
}

/// Rounds a slider value to the control's step and keeps it in range.
pub fn snap(control: Control, value: f32) -> f32 {
    let (min, max) = control.spec().range;
    let (step, default) = (control.step(), control.spec().default_f32);
    // Dividing by a whole count per unit keeps 0.3 at 0.3 rather than 30 × 0.01.
    let per_unit = step.recip().round();
    let stepped = if per_unit > 1.0 {
        (value * per_unit).round() / per_unit
    } else {
        (value / step).round() * step
    }
    .clamp(min, max);
    // A default off the step grid (the zone edges' Oklab anchor) stays reachable.
    if (stepped - default).abs() < step / 2.0 {
        default
    } else {
        stepped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_values_snap_to_their_step_inside_their_range() {
        assert_eq!(snap(Control::Exposure, 1.234), 1.23);
        assert_eq!(snap(Control::Contrast, 12.6), 13.0);
        let (_, max) = Control::Exposure.spec().range;
        assert_eq!(snap(Control::Exposure, max + 3.0), max);
        let anchor = Control::ShadowEdge.spec().default_f32;
        assert_eq!(snap(Control::ShadowEdge, anchor + 0.003), anchor);
        assert_eq!(snap(Control::ShadowEdge, 0.3), 0.3);
    }
}
