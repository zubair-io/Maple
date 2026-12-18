//! Colour grading, as the Mac's EditorColorGrading: a wheel for each tonal zone with its
//! luminance slider under it, Balance and Blending, and the tonal zone weights strip with
//! a handle on each zone edge. A wheel's angle is the zone's hue and the puck's distance
//! from the centre its saturation; the strip plots raw-core's own zone weights.
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::{Arc, OnceLock},
};

use gpui::{
    accesskit::Role, canvas, div, img, point, prelude::*, px, relative, AnyElement, Bounds,
    BoxShadow, Context, FontWeight, Hsla, ImageSource, MouseButton, MouseDownEvent, PathBuilder,
    Pixels, Point, RenderImage, Rgba, SharedString,
};
use maple_sidecar::controls::{Control, GRADE_ZONES};
use raw_core::{
    airport_tokens::AIRPORT_GRADE_ZONE_STRENGTH,
    stages::color_grade::{zone_edges, zone_weights_with_edges},
};

use crate::{app::Browser, chrome::eyebrow, theme::space};

/// The Mac's MuiColorGradingPanel wheel, with its padding.
const WHEEL: f32 = 96.0;
const WHEEL_PADDING: f32 = 4.0;
const PUCK: f32 = 18.0;
const STRIP_HEIGHT: f32 = 88.0;
const HANDLE: f32 = 10.0;
/// The Mac's minimum hit target, centred on the handle.
const HANDLE_HIT: f32 = 44.0;
/// A handle's centre from the strip's top (shadow) or bottom (highlight) edge.
const HANDLE_INSET: f32 = 22.0;
const CURVE_STEPS: usize = 64;

/// What a drag in the grading section moves: a zone's wheel, or a zone edge's handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Wheel(usize),
    Edge(Control),
    /// The white balance pad, which shares the section's press-and-follow gesture.
    Pad,
}

/// Where the panel last drew the parts a drag reads its position against.
#[derive(Default)]
pub struct Places {
    pub tracks: HashMap<Control, Bounds<Pixels>>,
    wheels: [Option<Bounds<Pixels>>; 4],
    strip: Option<Bounds<Pixels>>,
    pub(super) pad: Option<Bounds<Pixels>>,
}

#[derive(Default)]
pub struct Gestures {
    pub held: Option<Held>,
    pub places: Rc<RefCell<Places>>,
}

/// The hue (degrees from 3 o'clock, counter-clockwise) and saturation (0 to 100) at an
/// offset from the wheel's centre; past the rim is full saturation.
fn hue_saturation(dx: f32, dy: f32, radius: f32) -> (f32, f32) {
    let saturation = ((dx * dx + dy * dy).sqrt() / radius.max(1.0)).min(1.0) * 100.0;
    let hue = (-dy).atan2(dx).to_degrees().rem_euclid(360.0);
    (hue, saturation)
}

/// The puck's offset from the wheel's centre, as fractions of the radius.
fn puck_offset(hue: f32, saturation: f32) -> (f32, f32) {
    let reach = saturation.clamp(0.0, 100.0) / 100.0;
    let angle = hue.to_radians();
    (reach * angle.cos(), -reach * angle.sin())
}

/// HSV with full value, as display-encoded 0–1 RGB channels.
fn hue_colour(hue: f32, saturation: f32) -> [f32; 3] {
    let sector = hue.rem_euclid(360.0) / 60.0;
    let fraction = sector - sector.floor();
    let (full, low) = (1.0, 1.0 - saturation);
    let (falling, rising) = (
        1.0 - saturation * fraction,
        1.0 - saturation * (1.0 - fraction),
    );
    match sector as u32 {
        0 => [full, rising, low],
        1 => [falling, full, low],
        2 => [low, full, rising],
        3 => [low, falling, full],
        4 => [rising, low, full],
        _ => [full, low, falling],
    }
}

/// The edge value at a position across the strip: the strip plots tone after Balance's
/// warp, so a position maps back through it.
fn edge_at(position: f32, balance: f32) -> f32 {
    position.clamp(0.0, 1.0).powf(balance_exponent(balance))
}

fn plot_position(edge: f32, balance: f32) -> f32 {
    edge.clamp(0.0, 1.0).powf(1.0 / balance_exponent(balance))
}

fn balance_exponent(balance: f32) -> f32 {
    (-balance.clamp(-100.0, 100.0) / 100.0).exp2()
}

/// The hue ring with a white centre, drawn once at twice the wheel's size.
fn wheel_image() -> Arc<RenderImage> {
    static WHEEL_IMAGE: OnceLock<Arc<RenderImage>> = OnceLock::new();
    WHEEL_IMAGE
        .get_or_init(|| {
            let side = (WHEEL * 2.0) as u32;
            let radius = side as f32 / 2.0;
            let bytes = (0..side * side)
                .flat_map(|index| {
                    let dx = (index % side) as f32 + 0.5 - radius;
                    let dy = (index / side) as f32 + 0.5 - radius;
                    let distance = (dx * dx + dy * dy).sqrt();
                    let coverage = (radius - distance + 0.5).clamp(0.0, 1.0);
                    let (hue, saturation) = hue_saturation(dx, dy, radius);
                    let [r, g, b] = hue_colour(hue, saturation / 100.0);
                    let byte = |channel: f32| (channel * 255.0).round() as u8;
                    [byte(b), byte(g), byte(r), byte(coverage)]
                })
                .collect::<Vec<u8>>();
            let buffer = image::RgbaImage::from_raw(side, side, bytes).expect("sized buffer");
            Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))
        })
        .clone()
}

fn puck_colour(hue: f32, saturation: f32) -> Hsla {
    let [r, g, b] = hue_colour(hue, saturation.clamp(0.0, 100.0) / 100.0);
    Rgba { r, g, b, a: 1.0 }.into()
}

impl Browser {
    /// Moves what `held` names to the pointer.
    pub(super) fn drag_grade(
        &mut self,
        held: Held,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let places = editor.grade.places.clone();
        let places = places.borrow();
        match held {
            Held::Wheel(zone) => {
                let Some(bounds) = places.wheels[zone] else {
                    return;
                };
                let centre = bounds.center();
                let (hue, saturation) = hue_saturation(
                    f32::from(position.x - centre.x),
                    f32::from(position.y - centre.y),
                    f32::from(bounds.size.width) / 2.0,
                );
                let [hue_control, saturation_control, _] = GRADE_ZONES[zone].1;
                editor.set(hue_control, hue.round().rem_euclid(360.0));
                editor.set(saturation_control, saturation);
            }
            Held::Edge(control) => {
                let Some(bounds) = places.strip else {
                    return;
                };
                let across = f32::from(position.x - bounds.origin.x) / f32::from(bounds.size.width);
                let balance = editor.value(Control::GradeBalance).unwrap_or_default();
                editor.set(control, edge_at(across, balance));
            }
            Held::Pad => {
                let Some(bounds) = places.pad else {
                    return;
                };
                editor.drag_pad(bounds, position);
            }
        }
        cx.notify();
    }

    fn hold_grade(&mut self, held: Held, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let outside_wheel = match held {
            Held::Wheel(zone) => editor.grade.places.borrow().wheels[zone].is_none_or(|bounds| {
                let offset = event.position - bounds.center();
                let radius = f32::from(bounds.size.width) / 2.0;
                f32::from(offset.x).hypot(f32::from(offset.y)) > radius
            }),
            Held::Edge(_) | Held::Pad => false,
        };
        if outside_wheel {
            return;
        }
        if let (Held::Edge(control), 2) = (held, event.click_count) {
            editor.grade.held = None;
            editor.reset(control);
            cx.notify();
            return;
        }
        editor.grade.held = Some(held);
        self.drag_grade(held, event.position, cx);
    }

    pub(super) fn grade_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref()?;
        let theme = &self.theme;
        let value = |control: Control| editor.value(control).unwrap_or_default();
        let zones = GRADE_ZONES
            .iter()
            .enumerate()
            .map(|(zone, (title, controls))| {
                let [hue_control, saturation_control, luminance] = *controls;
                let (hue, saturation) = (value(hue_control), value(saturation_control));
                let (x, y) = puck_offset(hue, saturation);
                let places = editor.grade.places.clone();
                let wheel = div()
                    .id(SharedString::from(format!(
                        "editor-color-grading-{}-wheel",
                        title.to_lowercase()
                    )))
                    .role(Role::Slider)
                    .aria_label(SharedString::from(format!("{title} colour wheel")))
                    .aria_value(SharedString::from(format!(
                        "Hue {hue:.0} degrees, saturation {saturation:.0} percent"
                    )))
                    .relative()
                    .size(px(WHEEL))
                    .m(px(WHEEL_PADDING))
                    .cursor_pointer()
                    .child(img(ImageSource::Render(wheel_image())).size_full())
                    .child(
                        canvas(
                            move |bounds, _, _| places.borrow_mut().wheels[zone] = Some(bounds),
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
                            .left(relative(0.5 + x / 2.0))
                            .top(relative(0.5 + y / 2.0))
                            .ml(px(-PUCK / 2.0))
                            .mt(px(-PUCK / 2.0))
                            .size(px(PUCK))
                            .rounded_full()
                            .bg(puck_colour(hue, saturation))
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
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.hold_grade(Held::Wheel(zone), event, cx)
                        }),
                    );
                div()
                    .id(SharedString::from(format!(
                        "editor-color-grading-zone-{}",
                        title.to_lowercase()
                    )))
                    .role(Role::Group)
                    .aria_label(*title)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space(1)))
                    .child(zone_title(title, theme.ink_muted))
                    .child(wheel)
                    .child(div().w_full().child(self.slider_row(
                        luminance,
                        format!("{title} Luminance").into(),
                        0.0,
                        cx,
                    )))
            });
        let grid = div()
            .grid()
            .grid_cols(2)
            .gap_x(px(14.0))
            .gap_y(px(space(4)))
            .pb(px(14.0))
            .px(px(super::panel::slider_inset()))
            .children(zones);
        Some(
            div()
                .id("editor-color-grading-panel")
                .role(Role::Group)
                .aria_label("Color Grading")
                .pt(px(space(2)))
                .child(
                    div()
                        .px(px(super::panel::slider_inset()))
                        .min_h(px(f32::from(raw_core::airport_tokens::AIRPORT_TARGET)))
                        .flex()
                        .items_center()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.ink_muted)
                        .child("Color Grading"),
                )
                .child(grid)
                .child(self.slider(Control::GradeBalance, "Balance".into(), cx))
                .child(self.slider(Control::GradeBlending, "Blending".into(), cx))
                .child(self.zone_strip(cx))
                .into_any_element(),
        )
    }

    fn zone_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let editor = self.editor.as_ref();
        let value = |control: Control| {
            editor
                .and_then(|editor| editor.value(control))
                .unwrap_or(control.spec().default_f32)
        };
        let (shadow, highlight) = (value(Control::ShadowEdge), value(Control::HighlightEdge));
        let (balance, blending) = (value(Control::GradeBalance), value(Control::GradeBlending));
        let colours = theme.grade_zones;
        let places = editor.map(|editor| editor.grade.places.clone());
        let curves = canvas(
            move |bounds, _, _| {
                if let Some(places) = &places {
                    places.borrow_mut().strip = Some(bounds);
                }
            },
            move |bounds: Bounds<Pixels>, _, window, _| {
                let edges = zone_edges(blending, shadow, highlight);
                let exponent = balance_exponent(balance);
                let usable = bounds.size.height - px(8.0);
                for (zone, colour) in colours.iter().enumerate() {
                    let mut path = PathBuilder::stroke(px(1.5));
                    for step in 0..=CURVE_STEPS {
                        let tone = step as f32 / CURVE_STEPS as f32;
                        let weight = zone_weights_with_edges(tone, exponent, edges)[zone];
                        let at = point(
                            bounds.origin.x + bounds.size.width * tone,
                            bounds.origin.y + px(4.0) + usable * (1.0 - weight),
                        );
                        if step == 0 {
                            path.move_to(at);
                        } else {
                            path.line_to(at);
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, colour.opacity(AIRPORT_GRADE_ZONE_STRENGTH as f32));
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let handle = |control: Control, edge: f32, colour: Hsla, from_top: bool| {
            let at = plot_position(edge, balance);
            let line = div()
                .absolute()
                .top(px(2.0))
                .bottom(px(2.0))
                .left(relative(at))
                .w(px(1.5))
                .bg(colour.opacity(0.65));
            let knob = div()
                .id(SharedString::from(match control {
                    Control::ShadowEdge => "color-grade-shadow-edge-handle",
                    _ => "color-grade-highlight-edge-handle",
                }))
                .role(Role::Slider)
                .aria_label(control.label())
                .aria_numeric_value(f64::from(edge))
                .absolute()
                .left(relative(at))
                .ml(px(-HANDLE_HIT / 2.0))
                .when(from_top, |knob| {
                    knob.top(px(HANDLE_INSET - HANDLE_HIT / 2.0))
                })
                .when(!from_top, |knob| {
                    knob.bottom(px(HANDLE_INSET - HANDLE_HIT / 2.0))
                })
                .size(px(HANDLE_HIT))
                .flex()
                .items_center()
                .justify_center()
                .cursor_ew_resize()
                .child(
                    div()
                        .size(px(HANDLE))
                        .rounded_full()
                        .bg(colour)
                        .border(px(1.0))
                        .border_color(gpui::black().opacity(0.6)),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.hold_grade(Held::Edge(control), event, cx)
                    }),
                );
            (line, knob)
        };
        let (shadow_line, shadow_knob) = handle(Control::ShadowEdge, shadow, colours[0], true);
        let (highlight_line, highlight_knob) =
            handle(Control::HighlightEdge, highlight, colours[2], false);
        div()
            .px(px(super::panel::slider_inset()))
            .py(px(space(2)))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(9.0))
                    .text_color(theme.ink_muted)
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(eyebrow("Tonal zone weights")),
                    )
                    .child(
                        div()
                            .font_family("Menlo")
                            .child(format!("Sh {shadow:.2} · Hi {highlight:.2}")),
                    ),
            )
            .child(
                div()
                    .id("editor-color-grading-zone-weights")
                    .role(Role::Group)
                    .aria_label("Tonal zone weights")
                    .relative()
                    .h(px(STRIP_HEIGHT))
                    .rounded(px(6.0))
                    .bg(theme.float)
                    .border(px(1.0))
                    .border_color(theme.line)
                    .child(curves)
                    .child(shadow_line)
                    .child(highlight_line)
                    .child(shadow_knob)
                    .child(highlight_knob),
            )
    }
}

fn zone_title(title: &str, colour: Hsla) -> impl IntoElement {
    div()
        .text_size(px(9.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour)
        .child(eyebrow(title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_reads_hue_counter_clockwise_from_three_o_clock() {
        let (hue, saturation) = hue_saturation(10.0, 0.0, 10.0);
        assert_eq!((hue, saturation), (0.0, 100.0));
        let (up, _) = hue_saturation(0.0, -5.0, 10.0);
        assert!((up - 90.0).abs() < 1e-4);
        assert_eq!(
            hue_saturation(0.0, 40.0, 10.0).1,
            100.0,
            "past the rim is full"
        );
        for (hue, saturation) in [(0.0, 0.0), (37.0, 50.0), (300.0, 100.0)] {
            let (x, y) = puck_offset(hue, saturation);
            let (back, reach) = hue_saturation(x * 10.0, y * 10.0, 10.0);
            assert!((reach - saturation).abs() < 1e-3);
            assert!(saturation == 0.0 || (back - hue).abs() < 1e-3);
        }
    }

    #[test]
    fn the_wheel_runs_from_white_to_the_pure_hue() {
        assert_eq!(hue_colour(0.0, 0.0), [1.0, 1.0, 1.0]);
        assert_eq!(hue_colour(0.0, 1.0), [1.0, 0.0, 0.0]);
        assert_eq!(hue_colour(120.0, 1.0), [0.0, 1.0, 0.0]);
        assert_eq!(hue_colour(240.0, 1.0), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn an_edge_handle_follows_balance_both_ways() {
        for balance in [-60.0, 0.0, 45.0] {
            for edge in [0.2, 0.564_622, 0.8] {
                let back = edge_at(plot_position(edge, balance), balance);
                assert!((back - edge).abs() < 1e-5);
            }
        }
        assert_eq!(edge_at(0.5, 0.0), 0.5);
    }

    #[test]
    fn the_zones_carry_hue_saturation_and_luminance() {
        for (_, controls) in GRADE_ZONES {
            assert_eq!(controls.map(Control::label), ["Hue", "Saturation", "Lum"]);
        }
    }
}
