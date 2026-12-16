//! The tone curve plot, as the Mac's ToneCurvePlot: a square with a quarter grid, the
//! dashed identity diagonal and the frame's histogram as a ghost behind the curve, which
//! is raw-core's own spline sampled, so the plot draws the shape the render applies. Each
//! point is its own element, so a screen reader can name it. Press a point to drag it,
//! press anywhere else to add a point there and drag that; as on the Mac, a point is
//! deleted only from the readout's Delete point.
use gpui::{
    accesskit::Role, canvas, div, point, prelude::*, px, relative, AnyElement, Bounds, Context,
    Hsla, MouseButton, MouseDownEvent, PathBuilder, Pixels, Point, SharedString, Window,
};
use maple_sidecar::controls::Control;
use raw_core::{
    stages::tone_curves::{
        parametric_axis_to_x, parametric_region_preview, parametric_splits, parametric_x_to_axis,
        point_curve_preview,
    },
    types::adjustment::{AdjustmentModel, ToneCurve, ToneCurvePoint},
};

use super::{
    curve::{Channel, Held},
    curve_edit,
    histogram::curves,
};
use crate::{app::Browser, theme::ui_radius};

const KNOT: f32 = 9.0;
/// The ring the Mac draws round the focused point.
const RING: f32 = 17.0;
const CURVE_SAMPLES: usize = 64;
const REGION_SAMPLES: usize = 64;
/// The Mac's grid, identity and endpoint-ring strengths, as fractions of the ink.
const GRID: f32 = 0.08;
const IDENTITY: f32 = 0.20;
const ENDPOINT: f32 = 0.30;
/// The histogram behind the curve is a ghost of the header's.
const GHOST: f32 = 0.22;
/// The active region's shading: its fill, its split guides, and how high it rises.
const REGION_FILL: f32 = 0.14;
const REGION_GUIDE: f32 = 0.28;
const REGION_RISE: f32 = 0.35;

/// A window position over the plot drawn at `bounds`, in curve units with y up.
fn curve_position(position: Point<Pixels>, bounds: Bounds<Pixels>) -> (f32, f32) {
    let width = f32::from(bounds.size.width).max(1.0);
    let height = f32::from(bounds.size.height).max(1.0);
    (
        f32::from(position.x - bounds.origin.x) / width,
        1.0 - f32::from(position.y - bounds.origin.y) / height,
    )
}

/// The parametric region a drag is shaping, numbered as raw-core's regions run:
/// shadows, darks, lights, highlights.
pub(super) fn active_region(dragging: Option<Control>, held: Option<Held>) -> Option<usize> {
    let control = match held {
        Some(Held::Split(control)) => Some(control),
        _ => dragging,
    }?;
    match control {
        Control::ParametricShadows | Control::ParametricShadowSplit => Some(0),
        Control::ParametricDarks | Control::ParametricMidtoneSplit => Some(1),
        Control::ParametricLights => Some(2),
        Control::ParametricHighlights | Control::ParametricHighlightSplit => Some(3),
        _ => None,
    }
}

/// What the plot's canvas paints.
struct Drawing {
    curve: Vec<(f32, f32)>,
    stroke: Hsla,
    ink: Hsla,
    region: Option<Region>,
}

/// The active region's window weight across the inputs, and its split points' inputs.
struct Region {
    weights: Vec<(f32, f32)>,
    splits: [f32; 3],
}

fn at(bounds: Bounds<Pixels>, (x, y): (f32, f32)) -> Point<Pixels> {
    point(
        bounds.origin.x + bounds.size.width * x,
        bounds.origin.y + bounds.size.height * (1.0 - y),
    )
}

/// How a set of lines is stroked: its colour, its width and its dash, if any.
struct Ink<'a> {
    colour: Hsla,
    width: f32,
    dash: Option<&'a [Pixels]>,
}

fn stroke_lines(window: &mut Window, lines: &[[(f32, f32); 2]], bounds: Bounds<Pixels>, ink: Ink) {
    let Ink {
        colour,
        width,
        dash,
    } = ink;
    let builder = PathBuilder::stroke(px(width));
    let mut path = match dash {
        Some(dash) => builder.dash_array(dash),
        None => builder,
    };
    for [from, to] in lines {
        path.move_to(at(bounds, *from));
        path.line_to(at(bounds, *to));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

fn paint(drawing: &Drawing, bounds: Bounds<Pixels>, window: &mut Window) {
    if let Some(Region { weights, splits }) = &drawing.region {
        let guides = splits.map(|x| [(x, 0.0), (x, 1.0)]);
        stroke_lines(
            window,
            &guides,
            bounds,
            Ink {
                colour: drawing.stroke.opacity(REGION_GUIDE),
                width: 0.75,
                dash: Some(&[px(2.0), px(3.0)]),
            },
        );
        let mut area = PathBuilder::fill();
        area.move_to(at(bounds, (0.0, 0.0)));
        for (x, weight) in weights {
            area.line_to(at(bounds, (*x, weight * REGION_RISE)));
        }
        area.line_to(at(bounds, (1.0, 0.0)));
        area.close();
        if let Ok(area) = area.build() {
            window.paint_path(area, drawing.stroke.opacity(REGION_FILL));
        }
    }
    let grid = [0.25, 0.5, 0.75]
        .iter()
        .flat_map(|&f| [[(f, 0.0), (f, 1.0)], [(0.0, f), (1.0, f)]]);
    stroke_lines(
        window,
        &grid.collect::<Vec<_>>(),
        bounds,
        Ink {
            colour: drawing.ink.opacity(GRID),
            width: 0.5,
            dash: None,
        },
    );
    stroke_lines(
        window,
        &[[(0.0, 0.0), (1.0, 1.0)]],
        bounds,
        Ink {
            colour: drawing.ink.opacity(IDENTITY),
            width: 0.75,
            dash: Some(&[px(3.0), px(4.0)]),
        },
    );
    let mut curve = PathBuilder::stroke(px(1.5));
    for (index, sample) in drawing.curve.iter().enumerate() {
        if index == 0 {
            curve.move_to(at(bounds, *sample));
        } else {
            curve.line_to(at(bounds, *sample));
        }
    }
    if let Ok(curve) = curve.build() {
        window.paint_path(curve, drawing.stroke);
    }
}

fn region_drawing(model: &AdjustmentModel, region: usize) -> Region {
    Region {
        weights: parametric_region_preview(model, region, REGION_SAMPLES),
        splits: parametric_splits(model).map(parametric_axis_to_x),
    }
}

impl Browser {
    /// The channel's stroke: the accent for Luma, the curve tokens for R, G and B.
    pub(super) fn curve_stroke(&self, channel: Channel) -> Hsla {
        match channel {
            Channel::Luma => self.theme.active,
            Channel::Red => self.theme.tone_curve[0],
            Channel::Green => self.theme.tone_curve[1],
            Channel::Blue => self.theme.tone_curve[2],
        }
    }

    pub(super) fn curve_plot(&self, side: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.editor.as_ref()?;
        let model = &editor.session()?.document.model;
        let theme = &self.theme;
        let (family, channel) = (editor.curve.family, editor.curve.channel);
        let points = editor.curve_points();
        let stroke = self.curve_stroke(channel);
        let region = (family == super::curve::Family::Scene)
            .then(|| active_region(editor.dragging, editor.curve.held))
            .flatten()
            .map(|region| region_drawing(model, region));
        let drawing = Drawing {
            curve: point_curve_preview(&ToneCurve::new(points.clone()), CURVE_SAMPLES),
            stroke,
            ink: theme.ink,
            region,
        };
        let places = editor.curve.places.clone();
        let painted = canvas(
            move |bounds, _, _| places.borrow_mut().plot = Some(bounds),
            move |bounds, _, window, _| paint(&drawing, bounds, window),
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let ghost = editor.histogram.clone().map(|histogram| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(curves(histogram, theme.histogram.map(|c| c.opacity(GHOST))))
        });
        let list = curve_edit::materialize(&points);
        let name = channel.label(family);
        let knots = list.iter().enumerate().map(|(index, &(x, y))| {
            let endpoint = curve_edit::is_endpoint(&points, index);
            let selected = editor.curve.selected == Some(index);
            self.knot(
                name,
                (index, list.len()),
                (x, y),
                endpoint,
                selected,
                stroke,
            )
        });
        Some(
            div()
                .id("editor-tone-curve-plot")
                .role(Role::Group)
                .aria_label(SharedString::from(format!("{name} tone curve")))
                .relative()
                .size(px(side))
                .rounded(px(ui_radius("sm")))
                .bg(theme.photo)
                .border(px(0.5))
                .border_color(theme.line)
                .cursor_crosshair()
                .children(ghost)
                .child(painted)
                .children(knots)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| this.press_plot(event, cx)),
                )
                .into_any_element(),
        )
    }

    fn knot(
        &self,
        channel: &str,
        (index, count): (usize, usize),
        (x, y): ToneCurvePoint,
        endpoint: bool,
        selected: bool,
        stroke: Hsla,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let label = format!(
            "{channel} curve point {} of {count}{}",
            index + 1,
            if endpoint { ", endpoint" } else { "" }
        );
        div()
            .id(SharedString::from(format!(
                "editor-tone-curve-knot-{index}"
            )))
            .role(Role::Slider)
            .aria_label(SharedString::from(label))
            .aria_selected(selected)
            .aria_numeric_value(f64::from((y * 100.0).round()))
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(100.0)
            .absolute()
            .left(relative(x))
            .top(relative(1.0 - y))
            .ml(px(-RING / 2.0))
            .mt(px(-RING / 2.0))
            .size(px(RING))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(selected, |ring| {
                ring.border(px(2.0)).border_color(theme.marker)
            })
            .child(
                div()
                    .size(px(KNOT))
                    .rounded_full()
                    .bg(theme.ink)
                    .border(px(if endpoint { 1.0 } else { 1.5 }))
                    .border_color(if endpoint {
                        theme.ink.opacity(ENDPOINT)
                    } else {
                        stroke
                    }),
            )
    }

    fn press_plot(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let Some(bounds) = editor.curve.places.borrow().plot else {
            return;
        };
        let (x, y) = curve_position(event.position, bounds);
        editor.press_curve(x, y);
        cx.notify();
    }

    /// Moves what a press in the tone curve section holds to the pointer.
    pub(super) fn drag_curve_held(
        &mut self,
        held: Held,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let (plot, splits) = {
            let places = editor.curve.places.borrow();
            (places.plot, places.splits)
        };
        match (held, plot, splits) {
            (Held::Point(_), Some(plot), _) => {
                let (x, y) = curve_position(position, plot);
                editor.drag_curve(x, y);
            }
            (Held::Split(control), _, Some(track)) => {
                let (x, _) = curve_position(position, track);
                editor.set_split(control, parametric_x_to_axis(x.clamp(0.0, 1.0)));
            }
            _ => return,
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plot_reads_the_pointer_with_y_up() {
        let bounds = Bounds::new(point(px(100.0), px(50.0)), gpui::size(px(200.0), px(200.0)));
        assert_eq!(
            curve_position(point(px(100.0), px(250.0)), bounds),
            (0.0, 0.0)
        );
        assert_eq!(
            curve_position(point(px(300.0), px(50.0)), bounds),
            (1.0, 1.0)
        );
        assert_eq!(
            curve_position(point(px(150.0), px(200.0)), bounds),
            (0.25, 0.25)
        );
    }

    #[test]
    fn a_drag_shades_the_region_it_shapes() {
        assert_eq!(
            active_region(Some(Control::ParametricLights), None),
            Some(2)
        );
        assert_eq!(
            active_region(None, Some(Held::Split(Control::ParametricMidtoneSplit))),
            Some(1)
        );
        assert_eq!(active_region(Some(Control::Exposure), None), None);
        assert_eq!(active_region(None, Some(Held::Point(1))), None);
    }
}
