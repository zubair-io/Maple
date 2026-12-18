//! Brush masks, as the Mac's `BrushRaster` and stroke capture: a layer painted onto the
//! photo as a series of dabs. The sidecar keeps the dabs; the picture the render samples
//! is stamped from them here, each pointer move adding only its own dabs.
use std::sync::Arc;

use gpui::{Pixels, Point};
use raw_core::types::{
    adjustment::AdjustmentModel, brush_raster_dims, BrushCanvas, BrushDab, LocalAdjustment, Mask,
    MaskRaster, PartialAdjustments, Point2,
};

use super::Spec;
use crate::editor::{white_balance::Pick, Editor};

mod view;

/// Dabs sit a quarter of the tip apart, so a fast drag still lays an unbroken stroke.
const SPACING: f32 = 0.25;
/// How far the stroke follows each pointer move; the rest steadies the hand.
const SMOOTHING: f32 = 0.4;
/// A pointer far outside the photo still paints its edge, without a runaway segment.
const REACH: std::ops::RangeInclusive<f32> = -1.0..=2.0;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// The tool's tip, copied into every dab it stamps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    /// A fraction of the photo's width.
    pub size: f32,
    pub feather: f32,
    pub flow: f32,
    pub erase: bool,
}

impl Default for Tip {
    fn default() -> Self {
        Self {
            size: 0.05,
            feather: 0.5,
            flow: 0.5,
            erase: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TipField {
    Size,
    Feather,
    Flow,
}

impl TipField {
    pub const ALL: [Self; 3] = [Self::Size, Self::Feather, Self::Flow];

    pub fn spec(self) -> Spec {
        let (label, min, step) = match self {
            Self::Size => ("Brush size", 0.2, 0.1),
            Self::Feather => ("Brush feather", 0.0, 1.0),
            Self::Flow => ("Flow", 1.0, 1.0),
        };
        Spec {
            label,
            min,
            max: if self == Self::Size { 50.0 } else { 100.0 },
            step,
            default: self.of(&Tip::default()),
        }
    }

    fn of(self, tip: &Tip) -> f32 {
        100.0
            * match self {
                Self::Size => tip.size,
                Self::Feather => tip.feather,
                Self::Flow => tip.flow,
            }
    }

    fn put(self, tip: &mut Tip, value: f32) {
        let field = match self {
            Self::Size => &mut tip.size,
            Self::Feather => &mut tip.feather,
            Self::Flow => &mut tip.flow,
        };
        *field = value / 100.0;
    }
}

/// Names a dab series' picture: FNV-1a over each dab's fields, as the Mac mints it.
fn digest(dabs: &[BrushDab]) -> String {
    let mixed = |hash: u64, value: u64| {
        (0..8).fold(hash, |hash, byte| {
            (hash ^ ((value >> (byte * 8)) & 0xff)).wrapping_mul(FNV_PRIME)
        })
    };
    let hash = dabs.iter().fold(FNV_OFFSET, |hash, dab| {
        let fields = [
            dab.center.x,
            dab.center.y,
            dab.radius,
            dab.feather,
            dab.weight,
        ];
        let hash = fields
            .iter()
            .fold(hash, |hash, field| mixed(hash, u64::from(field.to_bits())));
        (hash ^ u64::from(dab.erase)).wrapping_mul(FNV_PRIME)
    });
    format!("{hash:016x}")
}

/// The dabs a pointer segment lays, ending on `to` and never restamping `from`. The
/// photo's `aspect` makes the spacing even on the photo rather than in its unit square.
fn dabs_between(from: Point2, to: Point2, aspect: f32, tip: &Tip) -> Vec<BrushDab> {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    };
    let length = (to.x - from.x).hypot((to.y - from.y) / aspect);
    let steps = ((length / (tip.size * SPACING).max(1e-9)).ceil() as usize).max(1);
    (1..=steps)
        .map(|step| {
            let along = step as f32 / steps as f32;
            let center = Point2::new(
                from.x + (to.x - from.x) * along,
                from.y + (to.y - from.y) * along,
            );
            BrushDab::new(center, tip.size, tip.feather, tip.flow, tip.erase)
        })
        .collect()
}

fn reached(at: Point2) -> Point2 {
    Point2::new(
        at.x.clamp(*REACH.start(), *REACH.end()),
        at.y.clamp(*REACH.start(), *REACH.end()),
    )
}

struct Stroke {
    smoothed: Point2,
    pointer: Point2,
}

struct Painted {
    dabs: Vec<BrushDab>,
    canvas: BrushCanvas,
    size: (u32, u32),
    raster: Arc<MaskRaster>,
}

#[derive(Default)]
pub struct Brushes {
    pub tip: Tip,
    stroke: Option<Stroke>,
    /// One per painted layer, in layer order.
    painted: Vec<Painted>,
    /// Where the pointer is over the photo, for the tip's ring.
    hover: Option<Point<Pixels>>,
}

impl Brushes {
    /// Forgets a stroke in progress without painting the rest of it.
    pub(in crate::editor) fn drop_stroke(&mut self) {
        self.stroke = None;
    }

    fn repainted(kept: Option<Painted>, dabs: &[BrushDab], size: (u32, u32)) -> BrushCanvas {
        match kept.filter(|kept| kept.size == size && dabs.starts_with(&kept.dabs)) {
            Some(kept) => {
                let mut canvas = kept.canvas;
                canvas.stamp(&dabs[kept.dabs.len()..]);
                canvas
            }
            None => {
                let mut canvas = BrushCanvas::new(size.0, size.1);
                canvas.stamp(dabs);
                canvas
            }
        }
    }

    /// `model` with every painted layer bound to its picture, as the core binds them
    /// for a render that has no editor. A layer whose dabs only grew is stamped on.
    pub(in crate::editor) fn bound(
        &mut self,
        mut model: AdjustmentModel,
        photo: (u32, u32),
    ) -> AdjustmentModel {
        let size = brush_raster_dims(photo.0, photo.1);
        let first = model.mask_rasters.iter().map(|it| it.id).max().unwrap_or(0) + 1;
        let mut kept = std::mem::take(&mut self.painted).into_iter();
        let AdjustmentModel {
            local_adjustments,
            mask_rasters,
            ..
        } = &mut model;
        for layer in local_adjustments.iter_mut() {
            let Mask::Brush {
                dabs,
                digest: named,
                raster_id,
            } = &mut layer.mask
            else {
                continue;
            };
            if dabs.is_empty() {
                continue;
            }
            let id = first + self.painted.len() as u32;
            let name = digest(dabs);
            let painted = match kept.next() {
                Some(kept) if kept.dabs == *dabs && kept.size == size && kept.raster.id == id => {
                    kept
                }
                kept => {
                    let canvas = Self::repainted(kept, dabs, size);
                    let raster = MaskRaster::from_u8(id, &name, size.0, size.1, &canvas.bytes());
                    Painted {
                        dabs: dabs.clone(),
                        canvas,
                        size,
                        raster: Arc::new(raster),
                    }
                }
            };
            *named = name;
            *raster_id = id;
            mask_rasters.push(painted.raster.clone());
            self.painted.push(painted);
        }
        model
    }

    pub(super) fn picture(&self, dabs: &[BrushDab]) -> Option<Arc<MaskRaster>> {
        self.painted
            .iter()
            .find(|painted| painted.dabs == dabs)
            .map(|painted| painted.raster.clone())
    }
}

impl Editor {
    fn brush_layer(&self) -> Option<usize> {
        let (index, layer) = self.selected_mask()?;
        matches!(layer.mask, Mask::Brush { .. }).then_some(index)
    }

    /// True while a press on the photo paints the selected layer.
    pub fn brushing(&self) -> bool {
        self.masks.open
            && self.brush_layer().is_some()
            && self.masks.pick == Pick::Off
            && self.picker.state == Pick::Off
            && !self.showing_original()
    }

    /// One undo step; the new layer is the selected one, and empty until painted.
    pub fn add_brush_mask(&mut self) {
        self.edit_masks(|layers| {
            layers.push(LocalAdjustment::brush(PartialAdjustments::default()))
        });
        self.masks.selected = self.mask_layers().len().checked_sub(1);
        self.masks.component = 0;
        self.save();
    }

    pub fn tip(&self) -> Tip {
        self.masks.brushes.tip
    }

    pub fn set_erasing(&mut self, erase: bool) {
        self.masks.brushes.tip.erase = erase;
    }

    pub(super) fn tip_value(&self, field: TipField) -> f32 {
        field.of(&self.masks.brushes.tip)
    }

    pub(super) fn set_tip(&mut self, field: TipField, value: f32) {
        field.put(&mut self.masks.brushes.tip, value);
    }

    fn paint(&mut self, from: Point2, to: Point2) {
        let (Some(index), Some((width, height))) = (
            self.brush_layer(),
            self.session().map(|session| session.source.display),
        ) else {
            return;
        };
        let aspect = width as f32 / height.max(1) as f32;
        let laid = dabs_between(from, to, aspect, &self.masks.brushes.tip);
        self.edit_masks(|layers| {
            if let Some(Mask::Brush {
                dabs,
                digest: named,
                ..
            }) = layers.get_mut(index).map(|layer| &mut layer.mask)
            {
                dabs.extend(laid);
                *named = digest(dabs);
            }
        });
    }

    /// A press on the photo: one dab, and the start of a stroke.
    pub fn begin_stroke(&mut self, at: Point2) {
        if !self.brushing() {
            return;
        }
        let at = reached(at);
        self.masks.brushes.stroke = Some(Stroke {
            smoothed: at,
            pointer: at,
        });
        self.paint(at, at);
    }

    pub fn stroking(&self) -> bool {
        self.masks.brushes.stroke.is_some()
    }

    pub fn extend_stroke(&mut self, to: Point2) {
        let to = reached(to);
        let Some(stroke) = self.masks.brushes.stroke.as_mut() else {
            return;
        };
        let from = stroke.smoothed;
        let next = Point2::new(
            from.x + (to.x - from.x) * SMOOTHING,
            from.y + (to.y - from.y) * SMOOTHING,
        );
        stroke.smoothed = next;
        stroke.pointer = to;
        self.paint(from, next);
    }

    /// The stroke lands where the pointer was let go, and is one undo step.
    pub fn end_stroke(&mut self) {
        let Some(stroke) = self.masks.brushes.stroke.take() else {
            return;
        };
        if stroke.smoothed != stroke.pointer {
            self.paint(stroke.smoothed, stroke.pointer);
        }
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_core::types::rasterize_brush;

    fn painted(editor: &Editor) -> Vec<BrushDab> {
        match &editor.mask_layers()[0].mask {
            Mask::Brush { dabs, .. } => dabs.clone(),
            other => panic!("not a brush: {other:?}"),
        }
    }

    #[test]
    fn a_segment_lays_dabs_a_quarter_tip_apart_and_ends_on_the_pointer() {
        let tip = Tip {
            size: 0.1,
            ..Tip::default()
        };
        let from = Point2::new(0.2, 0.5);
        let laid = dabs_between(from, Point2::new(0.29, 0.5), 1.5, &tip);
        assert_eq!(laid.len(), 4);
        assert_eq!(laid[3].center, Point2::new(0.29, 0.5));
        assert!((laid[0].center.x - 0.2225).abs() < 1e-6);
        assert_eq!((laid[0].radius, laid[0].weight), (0.1, 0.5));
        assert_eq!(dabs_between(from, from, 1.5, &tip).len(), 1);
        let down = dabs_between(from, Point2::new(0.2, 0.635), 1.5, &tip);
        assert_eq!(down.len(), 4);
    }

    #[test]
    fn a_digest_names_the_series_and_changes_with_any_dab() {
        let dab = BrushDab::new(Point2::new(0.5, 0.5), 0.05, 0.5, 0.5, false);
        assert_eq!(digest(&[]), "cbf29ce484222325");
        assert_eq!(digest(&[dab]).len(), 16);
        assert_ne!(digest(&[dab]), digest(&[dab, dab]));
        let erasing = BrushDab { erase: true, ..dab };
        assert_ne!(digest(&[dab]), digest(&[erasing]));
    }

    #[test]
    fn a_stroke_is_one_undo_step_and_lands_where_it_was_let_go() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = crate::editor::curve::tests::editor(&folder);
        editor.open_masks();
        editor.add_brush_mask();
        assert!(editor.brushing());
        assert!(painted(&editor).is_empty());

        editor.begin_stroke(Point2::new(0.2, 0.5));
        editor.extend_stroke(Point2::new(0.6, 0.5));
        assert!(editor.stroking());
        editor.end_stroke();
        let dabs = painted(&editor);
        assert_eq!(dabs.first().unwrap().center, Point2::new(0.2, 0.5));
        assert_eq!(dabs.last().unwrap().center, Point2::new(0.6, 0.5));
        assert!(dabs.len() > 20);
        let Mask::Brush { digest: named, .. } = &editor.mask_layers()[0].mask else {
            panic!("not a brush");
        };
        assert_eq!(*named, digest(&dabs));

        editor.set_erasing(true);
        editor.begin_stroke(Point2::new(0.4, 0.5));
        editor.end_stroke();
        assert!(painted(&editor).last().unwrap().erase);
        assert_eq!(painted(&editor).len(), dabs.len() + 1);

        assert!(editor.undo());
        assert_eq!(painted(&editor), dabs);
        assert!(editor.undo());
        assert!(painted(&editor).is_empty());
    }

    #[test]
    fn a_painted_layer_is_bound_to_the_picture_its_dabs_stamp() {
        let dab = |x| BrushDab::new(Point2::new(x, 0.5), 0.05, 0.5, 0.5, false);
        let layer = |dabs: Vec<BrushDab>| LocalAdjustment {
            mask: Mask::Brush {
                dabs,
                digest: String::new(),
                raster_id: 0,
            },
            ..LocalAdjustment::brush(PartialAdjustments::default())
        };
        let model = |layers| AdjustmentModel {
            local_adjustments: layers,
            ..AdjustmentModel::default()
        };
        let mut brushes = Brushes::default();
        let first = vec![dab(0.2), dab(0.3)];
        let bound = brushes.bound(
            model(vec![layer(Vec::new()), layer(first.clone())]),
            (600, 400),
        );
        assert_eq!(bound.mask_rasters.len(), 1);
        let Mask::Brush {
            digest: named,
            raster_id,
            ..
        } = &bound.local_adjustments[1].mask
        else {
            panic!("not a brush");
        };
        assert_eq!((*raster_id, named.as_str()), (1, digest(&first).as_str()));
        assert!(matches!(
            bound.local_adjustments[0].mask,
            Mask::Brush { raster_id: 0, .. }
        ));
        let held = brushes.picture(&first).unwrap();
        assert!(Arc::ptr_eq(&held, &bound.mask_rasters[0]));
        let again = brushes.bound(model(vec![layer(first.clone())]), (600, 400));
        assert!(Arc::ptr_eq(&held, &again.mask_rasters[0]));

        let longer = vec![dab(0.2), dab(0.3), dab(0.7)];
        let grown = brushes.bound(model(vec![layer(longer.clone())]), (600, 400));
        let whole = rasterize_brush(&longer, 1024, 682);
        let stamped: Vec<u8> = grown.mask_rasters[0]
            .data
            .iter()
            .map(|weight| (weight * 255.0).round() as u8)
            .collect();
        assert_eq!(stamped, whole);
        assert_eq!(grown.mask_rasters[0].digest, digest(&longer));

        let shorter = brushes.bound(model(vec![layer(first.clone())]), (600, 400));
        assert_eq!(shorter.mask_rasters[0].digest, digest(&first));
        assert!(brushes
            .bound(model(Vec::new()), (600, 400))
            .mask_rasters
            .is_empty());
        assert!(brushes.picture(&first).is_none());
    }
}
