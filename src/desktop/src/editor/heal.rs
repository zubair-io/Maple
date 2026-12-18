//! The Heal tool: circular heal and clone spots, as the Mac's `RetouchPanel` and
//! `RetouchOverlay`. A press on the photo places a spot and drags its source; a press on
//! a disc moves it. RAW only, as on the other hosts.
mod overlay;
mod panel;

use raw_core::{
    image::ExifOrientation,
    pipeline::mask::display_to_sensor_norm,
    types::{
        retouch::{RetouchFrame, DEFAULT_RADIUS},
        Point2, RetouchKind, RetouchSpot,
    },
};

use super::{masks::Spec, Editor};

pub const MIN_RADIUS: f32 = 0.002;
pub const MAX_RADIUS: f32 = 0.2;
const SOURCE_REACH: f32 = 2.5;

const ORIENTATIONS: [ExifOrientation; 8] = [
    ExifOrientation::Normal,
    ExifOrientation::HorizontalFlip,
    ExifOrientation::Rotate180,
    ExifOrientation::VerticalFlip,
    ExifOrientation::Transpose,
    ExifOrientation::Rotate90,
    ExifOrientation::Transverse,
    ExifOrientation::Rotate270,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpotField {
    Size,
    Feather,
    Opacity,
}

impl SpotField {
    pub fn spec(self) -> Spec {
        let (label, min, max, step, default) = match self {
            Self::Size => ("Size", MIN_RADIUS * 100.0, MAX_RADIUS * 100.0, 0.1, 2.0),
            Self::Feather => ("Feather", 0.0, 100.0, 1.0, 50.0),
            Self::Opacity => ("Opacity", 0.0, 100.0, 1.0, 100.0),
        };
        Spec {
            label,
            min,
            max,
            step,
            default,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Destination,
    Source,
}

/// A disc held on the photo: where the spot and the pointer were when it was pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grab {
    index: usize,
    end: End,
    start: RetouchSpot,
    anchor: Point2,
}

#[derive(Default)]
pub struct Heal {
    pub open: bool,
    pub selected: Option<usize>,
    pub kind: RetouchKind,
    pub grabbed: Option<Grab>,
}

fn close(a: Point2, b: Point2) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

/// The orientation that takes a sensor point back to the display.
fn undoing(orientation: ExifOrientation) -> ExifOrientation {
    let probes = [Point2::new(0.2, 0.3), Point2::new(0.9, 0.6)];
    ORIENTATIONS
        .into_iter()
        .find(|back| {
            probes.into_iter().all(|probe| {
                let there = display_to_sensor_norm(probe, orientation);
                close(display_to_sensor_norm(there, *back), probe)
            })
        })
        .unwrap_or(ExifOrientation::Normal)
}

/// A list an older Maple stored over the sensor, over the upright photo: the inverse of
/// raw-core's `orient_spots_to_sensor`, the radius re-expressed against the upright width.
fn upright(
    spots: &[RetouchSpot],
    frame: RetouchFrame,
    orientation: ExifOrientation,
    sensor: (u32, u32),
) -> Vec<RetouchSpot> {
    if frame == RetouchFrame::Upright || orientation == ExifOrientation::Normal || sensor.1 == 0 {
        return spots.to_vec();
    }
    let back = undoing(orientation);
    let upright_width = if orientation.swaps_wh() {
        sensor.1
    } else {
        sensor.0
    };
    let scale = sensor.0 as f32 / upright_width.max(1) as f32;
    spots
        .iter()
        .map(|spot| RetouchSpot {
            center: display_to_sensor_norm(spot.center, back),
            source: display_to_sensor_norm(spot.source, back),
            radius: spot.radius * scale,
            ..*spot
        })
        .collect()
}

fn placed(kind: RetouchKind, at: Point2, radius: f32) -> RetouchSpot {
    let reach = radius * SOURCE_REACH;
    let across = if at.x + reach <= 1.0 {
        at.x + reach
    } else {
        at.x - reach
    };
    RetouchSpot::new(kind, at, Point2::new(across, at.y), radius)
}

/// Which of `spot`'s discs holds `at`, the destination first. `aspect` is the photo's
/// width over its height: a spot is a circle in pixels.
pub fn disc_at(spot: &RetouchSpot, with_source: bool, at: Point2, aspect: f32) -> Option<End> {
    let inside = |disc: Point2| {
        let (across, down) = (at.x - disc.x, (at.y - disc.y) / aspect);
        across.hypot(down) <= spot.radius
    };
    if inside(spot.center) {
        Some(End::Destination)
    } else {
        (with_source && inside(spot.source)).then_some(End::Source)
    }
}

pub fn spot_name(spot: &RetouchSpot, index: usize) -> String {
    let kind = match spot.kind {
        RetouchKind::Heal => "Heal",
        RetouchKind::Clone => "Clone",
    };
    format!("{kind} {}", index + 1)
}

impl Editor {
    pub fn can_heal(&self) -> bool {
        self.session()
            .is_some_and(|session| session.source.raw.is_some())
    }

    pub fn healing(&self) -> bool {
        self.heal.open
    }

    /// The spots over the upright photo, whichever frame the sidecar stored them in.
    pub fn spots(&self) -> Vec<RetouchSpot> {
        let Some(session) = self.session() else {
            return Vec::new();
        };
        let model = &session.document.model;
        match session.source.raw.as_ref() {
            Some(raw) => upright(
                &model.retouch_spots,
                model.retouch_frame,
                raw.orientation,
                (raw.width, raw.height),
            ),
            None => model.retouch_spots.clone(),
        }
    }

    pub fn selected_spot(&self) -> Option<(usize, RetouchSpot)> {
        let index = self.heal.selected?;
        Some((index, *self.spots().get(index)?))
    }

    pub fn select_spot(&mut self, index: usize) {
        self.heal.selected = Some(index);
        if let Some(spot) = self.spots().get(index) {
            self.heal.kind = spot.kind;
        }
    }

    pub fn open_heal(&mut self) {
        if !self.can_heal() {
            return;
        }
        self.close_crop();
        self.close_masks();
        self.keyed = None;
        self.heal.open = true;
    }

    pub fn close_heal(&mut self) {
        self.heal.open = false;
        self.masks.keyed = None;
        self.end_heal_gesture();
    }

    /// An edit leaves the list over the upright photo, stamped so.
    fn edit_spots(&mut self, edit: impl FnOnce(&mut Vec<RetouchSpot>)) {
        let mut spots = self.spots();
        edit(&mut spots);
        let Some(session) = self.session_mut() else {
            return;
        };
        let model = &mut session.document.model;
        if spots != model.retouch_spots || model.retouch_frame != RetouchFrame::Upright {
            model.retouch_spots = spots;
            model.retouch_frame = RetouchFrame::Upright;
            self.generation += 1;
            self.request();
        }
    }

    fn aspect(&self) -> f32 {
        self.session().map_or(1.0, |session| {
            let (width, height) = session.source.display;
            width as f32 / height.max(1) as f32
        })
    }

    /// A press on the photo at `at`: takes the disc there, or places a spot and holds
    /// its source.
    pub fn press_spot(&mut self, at: Point2) {
        let spots = self.spots();
        let aspect = self.aspect();
        let selected = self.heal.selected;
        let first =
            selected.and_then(|index| Some((index, disc_at(spots.get(index)?, true, at, aspect)?)));
        let hit = first.or_else(|| {
            spots
                .iter()
                .enumerate()
                .rev()
                .find_map(|(index, spot)| Some((index, disc_at(spot, false, at, aspect)?)))
        });
        if let Some((index, end)) = hit {
            self.select_spot(index);
            self.heal.grabbed = Some(Grab {
                index,
                end,
                start: spots[index],
                anchor: at,
            });
            return;
        }
        let radius = self
            .selected_spot()
            .map_or(DEFAULT_RADIUS, |(_, spot)| spot.radius);
        let spot = placed(self.heal.kind, at, radius);
        self.edit_spots(|spots| spots.push(spot));
        let index = spots.len();
        self.heal.selected = Some(index);
        self.heal.grabbed = Some(Grab {
            index,
            end: End::Source,
            start: spot,
            anchor: spot.source,
        });
    }

    pub fn drag_spot(&mut self, to: Point2) {
        let Some(grab) = self.heal.grabbed else {
            return;
        };
        let moved = |from: Point2| {
            Point2::new(
                (from.x + to.x - grab.anchor.x).clamp(0.0, 1.0),
                (from.y + to.y - grab.anchor.y).clamp(0.0, 1.0),
            )
        };
        self.edit_spots(|spots| {
            if let Some(spot) = spots.get_mut(grab.index) {
                match grab.end {
                    End::Destination => spot.center = moved(grab.start.center),
                    End::Source => spot.source = moved(grab.start.source),
                }
            }
        });
    }

    pub fn end_heal_gesture(&mut self) {
        if self.heal.grabbed.take().is_some() {
            self.save();
        }
    }

    /// One undo step; the spot that takes its place is selected.
    pub fn delete_spot(&mut self, index: usize) {
        self.edit_spots(|spots| {
            if index < spots.len() {
                spots.remove(index);
            }
        });
        let count = self.spots().len();
        self.heal.selected = count.checked_sub(1).map(|last| index.min(last));
        self.save();
    }

    /// New spots take `kind`, and so does the selected one, as one undo step.
    pub fn set_spot_kind(&mut self, kind: RetouchKind) {
        self.heal.kind = kind;
        let Some(index) = self.heal.selected else {
            return;
        };
        self.edit_spots(|spots| {
            if let Some(spot) = spots.get_mut(index) {
                spot.kind = kind;
            }
        });
        self.save();
    }

    pub fn spot_value(&self, field: SpotField) -> Option<f32> {
        let (_, spot) = self.selected_spot()?;
        Some(match field {
            SpotField::Size => spot.radius * 100.0,
            SpotField::Feather => spot.feather * 100.0,
            SpotField::Opacity => spot.opacity * 100.0,
        })
    }

    pub(super) fn set_spot(&mut self, field: SpotField, value: f32) {
        let Some(index) = self.heal.selected else {
            return;
        };
        self.edit_spots(|spots| {
            if let Some(spot) = spots.get_mut(index) {
                match field {
                    SpotField::Size => spot.radius = value / 100.0,
                    SpotField::Feather => spot.feather = value / 100.0,
                    SpotField::Opacity => spot.opacity = value / 100.0,
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sensor_framed_list_comes_upright_and_goes_back_where_the_core_reads_it() {
        let stored = [RetouchSpot::new(
            RetouchKind::Heal,
            Point2::new(0.2, 0.3),
            Point2::new(0.6, 0.9),
            0.03,
        )];
        let sensor = (600, 400);
        for orientation in ORIENTATIONS {
            let shown = upright(&stored, RetouchFrame::Sensor, orientation, sensor);
            let back = display_to_sensor_norm(shown[0].center, orientation);
            assert!(close(back, stored[0].center), "{orientation:?}");
            let width = if orientation.swaps_wh() { 400.0 } else { 600.0 };
            assert!((shown[0].radius * width - 0.03 * 600.0).abs() < 1e-3);
            let kept = upright(&stored, RetouchFrame::Upright, orientation, sensor);
            assert_eq!(kept, stored);
        }
    }

    #[test]
    fn a_spot_is_a_circle_in_pixels_and_its_source_stays_on_the_photo() {
        let spot = placed(RetouchKind::Heal, Point2::new(0.5, 0.5), 0.1);
        assert_eq!(spot.source, Point2::new(0.75, 0.5));
        assert_eq!(
            placed(RetouchKind::Clone, Point2::new(0.9, 0.5), 0.1)
                .source
                .x,
            0.65
        );
        let below = Point2::new(0.5, 0.5 + 0.15);
        assert_eq!(disc_at(&spot, true, below, 2.0), Some(End::Destination));
        assert_eq!(disc_at(&spot, true, below, 1.0), None);
        assert_eq!(disc_at(&spot, true, spot.source, 1.0), Some(End::Source));
        assert_eq!(disc_at(&spot, false, spot.source, 1.0), None);
    }

    #[test]
    fn placing_moving_and_deleting_are_one_undo_step_each() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = super::super::curve::tests::editor(&folder);
        editor.press_spot(Point2::new(0.25, 0.5));
        editor.drag_spot(Point2::new(0.5, 0.75));
        editor.end_heal_gesture();
        let (index, spot) = editor.selected_spot().unwrap();
        assert_eq!((index, spot.center), (0, Point2::new(0.25, 0.5)));
        assert!(close(spot.source, Point2::new(0.5, 0.75)));

        editor.press_spot(Point2::new(0.25, 0.5));
        editor.drag_spot(Point2::new(0.5, 0.5));
        editor.end_heal_gesture();
        assert!(close(editor.spots()[0].center, Point2::new(0.5, 0.5)));
        assert_eq!(editor.spots().len(), 1);

        editor.set_spot_kind(RetouchKind::Clone);
        let size = crate::editor::masks::Slide::Spot(SpotField::Size);
        editor.masks.held = Some(size);
        editor.set_mask(size, 250.0);
        editor.end_mask_slide();
        assert_eq!(editor.spot_value(SpotField::Size), Some(MAX_RADIUS * 100.0));
        assert!(editor.undo());
        assert_eq!(editor.spot_value(SpotField::Size), Some(2.0));
        assert!(editor.undo());
        assert_eq!(editor.spots()[0].kind, RetouchKind::Heal);
        assert!(editor.undo());
        assert!(close(editor.spots()[0].center, Point2::new(0.25, 0.5)));
        editor.delete_spot(0);
        assert!(editor.spots().is_empty() && editor.selected_spot().is_none());
        assert!(editor.undo());
        assert_eq!(editor.spots().len(), 1);
    }
}
