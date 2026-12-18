//! The Mask tool: linear and radial local-adjustment layers, as the Mac's `MaskPanel`.
//! Layers other hosts author (brushes, groups, people) are listed and their local
//! sliders work; only gradients and ellipses can be added or reshaped here.
mod brush;
mod coverage;
mod group;
mod handles;
mod keys;
mod overlay;
mod panel;
mod range;
pub(in crate::editor) mod sample;

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use gpui::{Bounds, Pixels, RenderImage};
use raw_core::types::{
    local_adjustment::controls::LOCAL_CONTROLS, LocalAdjustment, Mask, PartialAdjustments, Point2,
};

use super::{heal::SpotField, Editor};

pub use brush::TipField;
pub(in crate::editor) use overlay::{on_screen, stroke};
pub use range::RangeField;

const DEFAULT_FEATHER: f32 = 50.0;
const DEFAULT_RADIUS: f32 = 0.2;

type Field = fn(&mut PartialAdjustments) -> &mut Option<f32>;

/// In `LOCAL_CONTROLS` order, which the tests pin.
const FIELDS: [(&str, Field); 17] = [
    ("exposure", |it| &mut it.exposure),
    ("contrast", |it| &mut it.contrast),
    ("highlights", |it| &mut it.highlights),
    ("shadows", |it| &mut it.shadows),
    ("whites", |it| &mut it.whites),
    ("blacks", |it| &mut it.blacks),
    ("hue", |it| &mut it.hue),
    ("saturation", |it| &mut it.saturation),
    ("vibrance", |it| &mut it.vibrance),
    ("temperature", |it| &mut it.temperature),
    ("tint", |it| &mut it.tint),
    ("texture", |it| &mut it.texture),
    ("clarity", |it| &mut it.clarity),
    ("dehaze", |it| &mut it.dehaze),
    ("sharpness", |it| &mut it.sharpness),
    ("luminance_noise", |it| &mut it.luminance_noise),
    ("defringe", |it| &mut it.defringe),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slide {
    Feather,
    Opacity,
    Local(usize),
    Range(RangeField),
    Spot(SpotField),
    Tip(TipField),
}

pub struct Spec {
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
}

impl Slide {
    pub fn spec(self) -> Spec {
        match self {
            Self::Feather => Spec {
                label: "Feather",
                min: 0.0,
                max: 100.0,
                step: 1.0,
                default: DEFAULT_FEATHER,
            },
            Self::Opacity => Spec {
                label: "Opacity",
                min: 0.0,
                max: 100.0,
                step: 1.0,
                default: 100.0,
            },
            Self::Spot(field) => field.spec(),
            Self::Range(field) => field.spec(),
            Self::Tip(field) => field.spec(),
            Self::Local(index) => {
                let control = LOCAL_CONTROLS[index];
                Spec {
                    label: control.label,
                    min: control.min,
                    max: control.max,
                    step: control.step,
                    default: 0.0,
                }
            }
        }
    }

    fn snapped(self, value: f32) -> f32 {
        let spec = self.spec();
        let per_unit = spec.step.recip().round();
        let stepped = if per_unit > 1.0 {
            (value * per_unit).round() / per_unit
        } else {
            (value / spec.step).round() * spec.step
        };
        stepped.clamp(spec.min, spec.max)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Linear,
    Radial,
}

#[derive(Default)]
pub struct Masks {
    pub open: bool,
    pub selected: Option<usize>,
    /// The shape in hand when the selected layer's mask is a group.
    pub component: usize,
    pub held: Option<Slide>,
    /// The slider the arrow keys move.
    pub keyed: Option<Slide>,
    pub grabbed: Option<handles::Handle>,
    tracks: Rc<RefCell<HashMap<Slide, Bounds<Pixels>>>>,
    coverage: coverage::Coverage,
    pub(in crate::editor) pick: super::white_balance::Pick,
    pub(in crate::editor) brushes: brush::Brushes,
    pick_request: u64,
}

impl Masks {
    pub(in crate::editor) fn release_coverage(&mut self) -> Option<Arc<RenderImage>> {
        self.coverage.release()
    }

    /// The measured tracks belong to the rows drawn last; a panel forgets them as it draws.
    pub(in crate::editor) fn forget_tracks(&self) {
        self.tracks.borrow_mut().clear();
    }
}

pub fn layer_name(layer: &LocalAdjustment, index: usize) -> String {
    let kind = match &layer.mask {
        Mask::Linear { .. } => "Linear",
        Mask::Radial { .. } => "Radial",
        Mask::Brush { .. } => "Brush",
        Mask::Bitmap { .. } => "Subject",
        Mask::Everywhere => "Whole photo",
        Mask::Group(_) => "Mask group",
    };
    format!("{kind} {}", index + 1)
}

fn feather_of(mask: &mut Mask) -> Option<&mut f32> {
    match mask {
        Mask::Linear { feather, .. } | Mask::Radial { feather, .. } => Some(feather),
        _ => None,
    }
}

fn value_of(layer: &LocalAdjustment, slide: Slide, component: usize) -> Option<f32> {
    let mut layer = layer.clone();
    match slide {
        Slide::Feather => feather_of(&mut group::leaf(&layer.mask, component).clone())
            .map(|feather| *feather * 100.0),
        Slide::Opacity => group::opacity(&layer),
        Slide::Local(index) => Some((FIELDS[index].1)(&mut layer.adjustments).unwrap_or(0.0)),
        Slide::Range(field) => range::value(&layer, field),
        Slide::Spot(_) | Slide::Tip(_) => None,
    }
}

fn with_value(layer: &mut LocalAdjustment, slide: Slide, value: f32, component: usize) {
    match slide {
        Slide::Feather => {
            layer.mask = group::with_leaf(&layer.mask, component, |leaf| {
                let mut leaf = leaf.clone();
                if let Some(feather) = feather_of(&mut leaf) {
                    *feather = value / 100.0;
                }
                leaf
            });
        }
        Slide::Opacity => group::set_opacity(layer, value),
        Slide::Local(index) => {
            *(FIELDS[index].1)(&mut layer.adjustments) = (value != 0.0).then_some(value);
        }
        Slide::Range(field) => range::set(layer, field, value),
        Slide::Spot(_) | Slide::Tip(_) => {}
    }
}

/// A new layer as the other hosts start one: a gradient across the middle, or an ellipse
/// that is a circle on the photo whatever its shape.
fn fresh(shape: Shape, (width, height): (u32, u32)) -> LocalAdjustment {
    let adjustments = PartialAdjustments::default();
    match shape {
        Shape::Linear => {
            LocalAdjustment::linear(Point2::new(0.3, 0.5), Point2::new(0.7, 0.5), adjustments)
        }
        Shape::Radial => {
            let aspect = width as f32 / height.max(1) as f32;
            let radii = Point2::new(DEFAULT_RADIUS, DEFAULT_RADIUS * aspect);
            LocalAdjustment::radial(Point2::new(0.5, 0.5), radii, adjustments)
        }
    }
}

impl Editor {
    pub fn masking(&self) -> bool {
        self.masks.open
    }

    pub fn mask_layers(&self) -> &[LocalAdjustment] {
        self.session()
            .map_or(&[], |session| &session.document.model.local_adjustments)
    }

    pub fn selected_mask(&self) -> Option<(usize, &LocalAdjustment)> {
        let index = self.masks.selected?;
        Some((index, self.mask_layers().get(index)?))
    }

    pub fn open_masks(&mut self) {
        self.close_crop();
        self.close_heal();
        self.keyed = None;
        self.masks.open = true;
        if self.selected_mask().is_none() {
            self.masks.selected = (!self.mask_layers().is_empty()).then_some(0);
        }
    }

    pub fn close_masks(&mut self) {
        self.masks.open = false;
        self.masks.pick = super::white_balance::Pick::Off;
        self.end_stroke();
        self.masks.keyed = None;
        self.end_mask_slide();
    }

    fn edit_masks(&mut self, edit: impl FnOnce(&mut Vec<LocalAdjustment>)) {
        let Some(session) = self.session_mut() else {
            return;
        };
        let mut layers = session.document.model.local_adjustments.clone();
        edit(&mut layers);
        if layers != session.document.model.local_adjustments {
            session.document.model.local_adjustments = layers;
            self.generation += 1;
            self.request();
        }
    }

    /// One undo step; the new layer is the selected one.
    pub fn add_mask(&mut self, shape: Shape) {
        let Some(display) = self.session().map(|session| session.source.display) else {
            return;
        };
        self.edit_masks(|layers| layers.push(fresh(shape, display)));
        self.masks.selected = self.mask_layers().len().checked_sub(1);
        self.masks.component = 0;
        self.save();
    }

    /// One undo step; the layer that takes its place is selected.
    pub fn delete_mask(&mut self, index: usize) {
        self.edit_masks(|layers| {
            if index < layers.len() {
                layers.remove(index);
            }
        });
        let count = self.mask_layers().len();
        self.masks.selected = count.checked_sub(1).map(|last| index.min(last));
        self.masks.component = 0;
        self.save();
    }

    pub fn mask_value(&self, slide: Slide) -> Option<f32> {
        if let Slide::Tip(field) = slide {
            return Some(self.tip_value(field));
        }
        value_of(self.selected_mask()?.1, slide, self.masks.component)
    }

    /// Moves a slider of the selected layer; the sidecar follows when the drag ends.
    pub fn set_mask(&mut self, slide: Slide, value: f32) {
        let value = slide.snapped(value);
        match slide {
            Slide::Spot(field) => return self.set_spot(field, value),
            Slide::Tip(field) => return self.set_tip(field, value),
            _ => {}
        }
        let Some(index) = self.masks.selected else {
            return;
        };
        let component = self.masks.component;
        self.edit_masks(|layers| {
            if let Some(layer) = layers.get_mut(index) {
                with_value(layer, slide, value, component);
            }
        });
    }

    /// Follows a dragged handle; the sidecar follows when the drag ends.
    pub fn reshape_mask(&mut self, handle: handles::Handle, to: Point2) {
        let Some(index) = self.masks.selected else {
            return;
        };
        let component = self.masks.component;
        self.edit_masks(|layers| {
            if let Some(layer) = layers.get_mut(index) {
                layer.mask = group::with_leaf(&layer.mask, component, |leaf| {
                    handles::dragged(leaf, handle, to)
                });
            }
        });
    }

    pub fn end_mask_slide(&mut self) {
        let (held, grabbed) = (self.masks.held.take(), self.masks.grabbed.take());
        if held.is_some() || grabbed.is_some() {
            self.save();
        }
    }

    pub fn mask_inverted(&self) -> Option<bool> {
        match self.selected_mask()?.1.mask {
            Mask::Radial { invert, .. } => Some(invert),
            _ => None,
        }
    }

    /// One undo step.
    pub fn set_mask_inverted(&mut self, inverted: bool) {
        let Some(index) = self.masks.selected else {
            return;
        };
        self.edit_masks(|layers| {
            if let Some(Mask::Radial { invert, .. }) = layers.get_mut(index).map(|it| &mut it.mask)
            {
                *invert = inverted;
            }
        });
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sliders_follow_the_core_table() {
        let names: Vec<&str> = FIELDS.iter().map(|(name, _)| *name).collect();
        let core: Vec<&str> = LOCAL_CONTROLS.iter().map(|control| control.name).collect();
        assert_eq!(names, core);
        assert_eq!(Slide::Local(0).snapped(0.52), 0.5);
        assert_eq!(Slide::Local(9).snapped(4000.0), 2000.0);
        assert_eq!(Slide::Feather.snapped(-3.0), 0.0);
    }

    #[test]
    fn a_new_ellipse_is_a_circle_on_the_photo() {
        let Mask::Radial { radii, .. } = fresh(Shape::Radial, (300, 200)).mask else {
            panic!("not an ellipse");
        };
        assert!((radii.x * 300.0 - radii.y * 200.0).abs() < 1e-3);
    }

    #[test]
    fn adding_sliding_and_deleting_are_one_undo_step_each() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = super::super::curve::tests::editor(&folder);
        editor.open_masks();
        assert!(editor.selected_mask().is_none());
        editor.add_mask(Shape::Linear);
        editor.add_mask(Shape::Radial);
        assert_eq!(editor.masks.selected, Some(1));
        assert_eq!(editor.mask_value(Slide::Feather), Some(50.0));

        editor.masks.held = Some(Slide::Local(0));
        editor.set_mask(Slide::Local(0), -0.4);
        editor.set_mask(Slide::Local(0), -1.02);
        editor.end_mask_slide();
        assert_eq!(editor.mask_value(Slide::Local(0)), Some(-1.0));
        assert_eq!(
            editor.mask_layers()[0].adjustments,
            PartialAdjustments::default()
        );
        editor.set_mask_inverted(true);
        assert_eq!(editor.mask_inverted(), Some(true));

        editor.delete_mask(1);
        assert_eq!(editor.masks.selected, Some(0));
        assert_eq!(editor.mask_inverted(), None);
        assert!(editor.undo());
        editor.masks.selected = Some(1);
        assert_eq!(editor.mask_inverted(), Some(true));
        assert!(editor.undo());
        assert!(editor.undo());
        assert_eq!(editor.mask_value(Slide::Local(0)), Some(0.0));
        assert!(editor.undo());
        assert!(editor.undo());
        assert!(!editor.can_undo());
        assert!(editor.mask_layers().is_empty());
    }
}
