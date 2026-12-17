//! The tone curve's edits, as the Mac's ToneCurveSection makes them: which family and
//! channel the plot shows, the point a press holds, and the point lists themselves.
//! Point lists are not sliders, so they bypass `Control`; a gesture writes the list on
//! every move and the sidecar once, when it ends, which makes the gesture one undo step.
use std::{cell::RefCell, rc::Rc};

use gpui::{Bounds, Pixels};
use maple_sidecar::controls::{Control, PARAMETRIC_SPLITS};
use raw_core::types::adjustment::{AdjustmentModel, ToneCurve, ToneCurveMode, ToneCurvePoint};

use super::{curve_edit, Editor};

/// Scene curves apply before the view transform, Display curves after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Scene,
    Display,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Luma,
    Red,
    Green,
    Blue,
}

pub const CHANNELS: [Channel; 4] = [Channel::Luma, Channel::Red, Channel::Green, Channel::Blue];

impl Family {
    pub fn label(self) -> &'static str {
        match self {
            Self::Scene => "Scene",
            Self::Display => "Display",
        }
    }

    /// The Mac's accessibility identifier suffix.
    pub fn id(self) -> &'static str {
        match self {
            Self::Scene => "sceneLinear",
            Self::Display => "display",
        }
    }
}

impl Channel {
    pub fn label(self, family: Family) -> &'static str {
        match (self, family) {
            (Self::Luma, Family::Scene) => "Luma",
            (Self::Luma, Family::Display) => "Master",
            (Self::Red, _) => "R",
            (Self::Green, _) => "G",
            (Self::Blue, _) => "B",
        }
    }
}

pub fn curve(model: &AdjustmentModel, family: Family, channel: Channel) -> &ToneCurve {
    match (family, channel) {
        (Family::Scene, Channel::Luma) => &model.tone_curve_luma,
        (Family::Scene, Channel::Red) => &model.tone_curve_red,
        (Family::Scene, Channel::Green) => &model.tone_curve_green,
        (Family::Scene, Channel::Blue) => &model.tone_curve_blue,
        (Family::Display, Channel::Luma) => &model.display_tone_curve_luma,
        (Family::Display, Channel::Red) => &model.display_tone_curve_red,
        (Family::Display, Channel::Green) => &model.display_tone_curve_green,
        (Family::Display, Channel::Blue) => &model.display_tone_curve_blue,
    }
}

fn with_curve(
    model: &AdjustmentModel,
    family: Family,
    channel: Channel,
    curve: ToneCurve,
) -> AdjustmentModel {
    let model = model.clone();
    match (family, channel) {
        (Family::Scene, Channel::Luma) => AdjustmentModel {
            tone_curve_luma: curve,
            ..model
        },
        (Family::Scene, Channel::Red) => AdjustmentModel {
            tone_curve_red: curve,
            ..model
        },
        (Family::Scene, Channel::Green) => AdjustmentModel {
            tone_curve_green: curve,
            ..model
        },
        (Family::Scene, Channel::Blue) => AdjustmentModel {
            tone_curve_blue: curve,
            ..model
        },
        (Family::Display, Channel::Luma) => AdjustmentModel {
            display_tone_curve_luma: curve,
            ..model
        },
        (Family::Display, Channel::Red) => AdjustmentModel {
            display_tone_curve_red: curve,
            ..model
        },
        (Family::Display, Channel::Green) => AdjustmentModel {
            display_tone_curve_green: curve,
            ..model
        },
        (Family::Display, Channel::Blue) => AdjustmentModel {
            display_tone_curve_blue: curve,
            ..model
        },
    }
}

/// Whether a curve is drawn on: Lightroom's straight corners count as untouched.
pub fn is_edited(model: &AdjustmentModel, family: Family, channel: Channel) -> bool {
    !curve_edit::is_straight(&curve(model, family, channel).points)
}

/// How many point curves are drawn on, plus a non-default mode: each counts as one edit.
pub fn edited_curves(model: &AdjustmentModel) -> usize {
    let drawn = [Family::Scene, Family::Display]
        .iter()
        .flat_map(|&family| CHANNELS.map(|channel| is_edited(model, family, channel)))
        .filter(|&edited| edited)
        .count();
    drawn + usize::from(model.tone_curve_mode != ToneCurveMode::default())
}

/// What a press in the tone curve section holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Point(usize),
    Split(Control),
}

/// Where the section last drew the parts a drag reads its position against.
#[derive(Default)]
pub struct Places {
    pub plot: Option<Bounds<Pixels>>,
    pub splits: Option<Bounds<Pixels>>,
}

pub struct CurveState {
    pub family: Family,
    pub channel: Channel,
    /// The point the readout shows, as an index into the materialized list.
    pub selected: Option<usize>,
    pub held: Option<Held>,
    /// The shown curve's points when the held point's gesture began.
    start: Option<Vec<ToneCurvePoint>>,
    pub places: Rc<RefCell<Places>>,
}

impl CurveState {
    /// Lets go of the held point and the selection, as an undo or redo does.
    pub fn release(&mut self) {
        self.held = None;
        self.selected = None;
        self.start = None;
    }
}

impl Default for CurveState {
    fn default() -> Self {
        Self {
            family: Family::Scene,
            channel: Channel::Luma,
            selected: None,
            held: None,
            start: None,
            places: Rc::default(),
        }
    }
}

impl Editor {
    /// The shown channel's stored points; empty is the identity.
    pub fn curve_points(&self) -> Vec<ToneCurvePoint> {
        self.session().map_or_else(Vec::new, |session| {
            curve(
                &session.document.model,
                self.curve.family,
                self.curve.channel,
            )
            .points
            .clone()
        })
    }

    /// Replaces the shown channel's points; the sidecar follows when the gesture ends.
    /// A list that draws the curve already there writes nothing.
    pub fn set_curve(&mut self, points: Vec<ToneCurvePoint>) {
        if !curve_edit::same_curve(&self.curve_points(), &points) {
            self.put_curve(curve_edit::stored(points));
        }
    }

    fn put_curve(&mut self, points: Vec<ToneCurvePoint>) {
        let (family, channel) = (self.curve.family, self.curve.channel);
        let Some(session) = self.session_mut() else {
            return;
        };
        let model = with_curve(
            &session.document.model,
            family,
            channel,
            ToneCurve::new(points),
        );
        if model != session.document.model {
            session.document.model = model;
            self.generation += 1;
            self.request();
        }
    }

    pub fn show_curve(&mut self, family: Family, channel: Channel) {
        self.curve.family = family;
        self.curve.channel = channel;
        self.curve.selected = None;
    }

    pub fn set_curve_mode(&mut self, mode: ToneCurveMode) {
        let Some(session) = self.session_mut() else {
            return;
        };
        if session.document.model.tone_curve_mode == mode {
            return;
        }
        session.document.model = AdjustmentModel {
            tone_curve_mode: mode,
            ..session.document.model.clone()
        };
        self.generation += 1;
        self.request();
        self.save();
    }

    /// Starts a gesture on the plot at `(x, y)` in curve units: grabs a point, which
    /// writes nothing until it moves, or adds one and grabs that.
    pub fn press_curve(&mut self, x: f32, y: f32) {
        let points = self.curve_points();
        let Some((list, index)) = curve_edit::press(&points, x, y) else {
            return;
        };
        self.curve.start = Some(points);
        self.curve.held = Some(Held::Point(index));
        self.curve.selected = Some(index);
        self.set_curve(list);
    }

    pub fn drag_curve(&mut self, x: f32, y: f32) {
        if let Some(Held::Point(index)) = self.curve.held {
            let moved = curve_edit::move_point(&self.curve_points(), index, x, y);
            self.set_curve(moved);
        }
    }

    pub fn delete_curve_point(&mut self, index: usize) {
        let points = self.curve_points();
        if curve_edit::is_endpoint(&points, index) {
            return;
        }
        self.curve.held = None;
        self.curve.selected = None;
        self.set_curve(curve_edit::remove(&points, index));
        self.save();
    }

    pub fn reset_curve(&mut self) {
        if curve_edit::is_straight(&self.curve_points()) {
            return;
        }
        self.curve.selected = None;
        self.set_curve(Vec::new());
        self.save();
    }

    /// Moves a split handle, held between its neighbours.
    pub fn set_split(&mut self, control: Control, value: f32) {
        let splits =
            PARAMETRIC_SPLITS.map(|split| self.value(split).unwrap_or(split.spec().default_f32));
        if let Some(handle) = PARAMETRIC_SPLITS.iter().position(|split| *split == control) {
            self.set(control, curve_edit::clamp_split(handle, value, splits));
        }
    }

    pub fn reset_splits(&mut self) {
        for split in PARAMETRIC_SPLITS {
            self.set(split, split.spec().default_f32);
        }
        self.save();
    }

    /// Ends a curve or split gesture; the whole gesture is one undo step. A point
    /// gesture that ends on the curve it began with puts those exact points back and
    /// leaves no step and no save, so Lightroom's straight curves stay as written.
    pub fn end_curve_gesture(&mut self) {
        let held = self.curve.held.take();
        match (held, self.curve.start.take()) {
            (Some(Held::Point(_)), Some(start))
                if curve_edit::same_curve(&start, &self.curve_points()) =>
            {
                self.put_curve(start)
            }
            _ => self.save(),
        }
    }
}

#[cfg(test)]
#[path = "curve_tests.rs"]
pub(super) mod tests;
