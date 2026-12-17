//! The crop tool, as the Mac's: while it is open the canvas shows the whole photo,
//! straightened, under the crop overlay; a handle resizes the crop, the inside moves it,
//! and the toolbar picks an aspect preset, straightens and resets. Each gesture, from
//! press to release, and each preset or reset is one undo step; one that changes
//! nothing leaves no step and no save. The geometry is raw-core's `canvas::crop`.
use std::{cell::RefCell, rc::Rc};

use gpui::{Bounds, Pixels};
use raw_core::{
    canvas::{
        centered_crop_for_aspect, crop_rect_in_view, fit_footprint, hit_test_handle, move_crop,
        resize_crop, view_point_to_normalized, CropAspectPreset, CropEdges, CropHandle,
        CropResizeOptions, Point, Size, CROP_ASPECT_PRESETS, CROP_HANDLE_TOLERANCE,
    },
    types::Crop,
};

use super::Editor;

/// The straighten slider's reach either way, in degrees, as on the Mac.
pub const STRAIGHTEN_LIMIT: f64 = 45.0;

/// Where the overlay and the straighten track were last drawn, in window points, for
/// drags to read the pointer against.
#[derive(Default)]
pub struct Places {
    pub overlay: Option<Bounds<Pixels>>,
    pub track: Option<Bounds<Pixels>>,
}

/// What a press holds until it is released.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    /// A handle or the inside; `start` and `from` are the crop and the pointer (in
    /// normalized image coordinates) at the press, which a move is measured from.
    Handle {
        handle: CropHandle,
        start: CropEdges,
        from: Point,
    },
    Straighten,
}

/// A gesture in progress: what it holds, the crop before it, and, when every edit
/// before it had been handed to the saver, the generation that save carried.
#[derive(Clone, Copy)]
struct Gesture {
    held: Held,
    before: Crop,
    saved: Option<u64>,
}

pub struct CropTool {
    /// The selected preset, an index into `CROP_ASPECT_PRESETS`.
    pub aspect: usize,
    held: Option<Gesture>,
    pub places: Rc<RefCell<Places>>,
}

impl CropTool {
    fn new() -> Self {
        Self {
            aspect: 0,
            held: None,
            places: Rc::default(),
        }
    }

    pub fn preset(&self) -> CropAspectPreset {
        CROP_ASPECT_PRESETS[self.aspect.min(CROP_ASPECT_PRESETS.len() - 1)]
    }
}

pub fn edges(crop: &Crop) -> CropEdges {
    CropEdges {
        top: f64::from(crop.top),
        left: f64::from(crop.left),
        bottom: f64::from(crop.bottom),
        right: f64::from(crop.right),
        angle: f64::from(crop.angle),
    }
}

/// How many clockwise quarter turns an imported `crs:CropAngle` of 90, 180 or 270
/// gives the presented photo; none for any other angle.
fn quarter_turns(angle: f64) -> u8 {
    let turns = (angle.rem_euclid(360.0) / 90.0).round();
    if (angle.rem_euclid(360.0) - turns * 90.0).abs() < 0.01 {
        turns as u8 % 4
    } else {
        0
    }
}

/// `edges` as they sit on the photo after `quarters` clockwise quarter turns, the
/// frame the crop tool shows and drags in.
fn turned(edges: CropEdges, quarters: u8) -> CropEdges {
    (0..quarters).fold(edges, |edges, _| CropEdges {
        left: 1.0 - edges.bottom,
        right: 1.0 - edges.top,
        top: edges.left,
        bottom: edges.right,
        angle: edges.angle,
    })
}

fn crop_of(edges: CropEdges) -> Crop {
    Crop {
        top: edges.top as f32,
        left: edges.left as f32,
        bottom: edges.bottom as f32,
        right: edges.right as f32,
        angle: edges.angle as f32,
    }
}

/// The angle at a fraction along the straighten track, to a tenth of a degree, as its
/// readout shows it.
pub fn angle_at(fraction: f64) -> f64 {
    let angle = (fraction.clamp(0.0, 1.0) * 2.0 - 1.0) * STRAIGHTEN_LIMIT;
    (angle * 10.0).round() / 10.0
}

/// Where an angle sits along the straighten track, 0 at its left end.
pub fn angle_fraction(angle: f64) -> f64 {
    ((angle / STRAIGHTEN_LIMIT + 1.0) / 2.0).clamp(0.0, 1.0)
}

/// The readout: one decimal and a degree sign.
pub fn angle_label(angle: f64) -> String {
    format!("{angle:.1}\u{b0}")
}

impl Editor {
    pub fn cropping(&self) -> bool {
        self.crop.is_some()
    }

    fn quarters(&self) -> u8 {
        self.session().map_or(0, |session| {
            quarter_turns(f64::from(session.document.model.crop.angle))
        })
    }

    /// The photo's uncropped size as presented, turned with the crop's quarter turns.
    pub fn crop_image(&self) -> Option<Size> {
        let quarters = self.quarters();
        self.session().map(|session| {
            let (width, height) = session.source.display;
            let (width, height) = if quarters % 2 == 1 {
                (height, width)
            } else {
                (width, height)
            };
            Size::new(f64::from(width), f64::from(height))
        })
    }

    /// The crop's edges on the presented photo.
    pub fn crop_edges(&self) -> Option<CropEdges> {
        let quarters = self.quarters();
        self.session()
            .map(|session| turned(edges(&session.document.model.crop), quarters))
    }

    /// The model crop for edges on the presented photo, turned back by the quarter
    /// turns they were shown with.
    fn stored(&self, shown: CropEdges) -> Crop {
        crop_of(turned(shown, (4 - self.quarters()) % 4))
    }

    pub fn crop_held(&self) -> Option<Held> {
        self.crop.as_ref()?.held.map(|gesture| gesture.held)
    }

    /// Opens the tool on the Free preset, showing the whole photo.
    pub fn open_crop(&mut self) {
        if self.cropping() || self.session().is_none() {
            return;
        }
        self.crop = Some(CropTool::new());
        self.request();
    }

    /// Puts the tool away; the canvas shows the cropped photo again.
    pub fn close_crop(&mut self) {
        if !self.cropping() {
            return;
        }
        self.release_crop();
        self.crop = None;
        self.request();
    }

    /// Free only unlocks; any other preset snaps the crop to the largest centred rect
    /// of its ratio, keeping the angle.
    pub fn select_aspect(&mut self, index: usize) {
        let (Some(image), Some(current)) = (self.crop_image(), self.crop_edges()) else {
            return;
        };
        let Some(tool) = self.crop.as_mut() else {
            return;
        };
        tool.aspect = index.min(CROP_ASPECT_PRESETS.len() - 1);
        let Some(ratio) = tool.preset().resolve(image) else {
            return;
        };
        let centered = self.stored(centered_crop_for_aspect(ratio, image, current.angle));
        self.apply_crop(centered);
        self.save();
    }

    pub fn can_reset_crop(&self) -> bool {
        self.session()
            .is_some_and(|session| !session.document.model.crop.is_identity())
    }

    /// Back to the whole photo, unstraightened, on the Free preset.
    pub fn reset_crop(&mut self) {
        if !self.can_reset_crop() {
            return;
        }
        if let Some(tool) = self.crop.as_mut() {
            tool.aspect = 0;
        }
        self.apply_crop(Crop::IDENTITY);
        self.save();
    }

    /// Starts a drag when `point` (overlay points, in a `viewport`-sized overlay) is on
    /// a handle or inside the crop; false when it is outside every handle.
    pub fn press_crop(&mut self, point: Point, viewport: Size) -> bool {
        let (Some(image), Some(current)) = (self.crop_image(), self.crop_edges()) else {
            return false;
        };
        let footprint = fit_footprint(viewport, image);
        let rect = crop_rect_in_view(current, footprint);
        let Some(handle) = hit_test_handle(point, rect, CROP_HANDLE_TOLERANCE) else {
            return false;
        };
        self.hold(Held::Handle {
            handle,
            start: current,
            from: view_point_to_normalized(point, footprint),
        })
    }

    pub fn drag_crop_to(&mut self, point: Point, viewport: Size) {
        let (
            Some(Held::Handle {
                handle,
                start,
                from,
            }),
            Some(image),
            Some(current),
        ) = (self.crop_held(), self.crop_image(), self.crop_edges())
        else {
            return;
        };
        let target = view_point_to_normalized(point, fit_footprint(viewport, image));
        let next = match handle {
            CropHandle::Move => move_crop(start, Size::new(target.x - from.x, target.y - from.y)),
            _ => resize_crop(
                current,
                handle,
                target,
                CropResizeOptions {
                    aspect: self
                        .crop
                        .as_ref()
                        .and_then(|tool| tool.preset().resolve(image)),
                    image,
                },
            ),
        };
        let next = self.stored(next);
        self.apply_crop(next);
    }

    pub fn press_straighten(&mut self, angle: f64) {
        if self.hold(Held::Straighten) {
            self.drag_straighten_to(angle);
        }
    }

    pub fn drag_straighten_to(&mut self, angle: f64) {
        let Some(current) = self
            .crop_edges()
            .filter(|_| self.crop_held() == Some(Held::Straighten))
        else {
            return;
        };
        let angle = angle.clamp(-STRAIGHTEN_LIMIT, STRAIGHTEN_LIMIT);
        let next = self.stored(CropEdges { angle, ..current });
        self.apply_crop(next);
    }

    /// Ends the gesture in progress: one undo step and a save, if it changed the crop.
    /// One that ends where it began leaves the editor as clean as it found it, so
    /// closing writes nothing either, unless the save before it failed meanwhile.
    pub fn release_crop(&mut self) {
        let Some(gesture) = self.crop.as_mut().and_then(|tool| tool.held.take()) else {
            return;
        };
        let changed = self
            .session()
            .is_some_and(|session| session.document.model.crop != gesture.before);
        if changed {
            self.save();
        } else if gesture.saved == Some(self.saved_generation) {
            self.saved_generation = self.generation;
        }
    }

    /// Drops a gesture without saving it, as undo does to whatever was in progress.
    pub(super) fn drop_crop_gesture(&mut self) {
        if let Some(tool) = self.crop.as_mut() {
            tool.held = None;
        }
    }

    /// Starts a gesture; one whose release was missed ends first, as its own step.
    fn hold(&mut self, held: Held) -> bool {
        self.release_crop();
        let Some(before) = self.session().map(|session| session.document.model.crop) else {
            return false;
        };
        let saved = (self.generation == self.saved_generation).then_some(self.saved_generation);
        match self.crop.as_mut() {
            Some(tool) => {
                tool.held = Some(Gesture {
                    held,
                    before,
                    saved,
                });
                true
            }
            None => false,
        }
    }

    /// Only the angle shows while the tool is open, so a rect change redraws the
    /// overlay without developing the photo again.
    fn apply_crop(&mut self, next: Crop) {
        let cropping = self.cropping();
        let Some(session) = self.session_mut() else {
            return;
        };
        let previous = session.document.model.crop;
        if next == previous {
            return;
        }
        session.document.model.crop = next;
        self.generation += 1;
        if next.angle != previous.angle || !cropping {
            self.request();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_straighten_track_spans_the_macs_range_in_tenths() {
        assert_eq!(angle_at(0.0), -45.0);
        assert_eq!(angle_at(0.5), 0.0);
        assert_eq!(angle_at(1.0), 45.0);
        assert_eq!(angle_at(0.5 + 7.53 / 90.0), 7.5);
        assert_eq!(angle_at(-1.0), -45.0);
        assert_eq!(angle_fraction(0.0), 0.5);
        assert_eq!(angle_fraction(45.0), 1.0);
        assert_eq!(angle_fraction(90.0), 1.0);
        assert_eq!(angle_label(7.5), "7.5\u{b0}");
    }

    #[test]
    fn edges_and_the_model_crop_convert_both_ways() {
        let crop = Crop {
            top: 0.25,
            left: 0.125,
            bottom: 0.75,
            right: 0.5,
            angle: -3.5,
        };
        assert_eq!(crop_of(edges(&crop)), crop);
        assert_eq!(edges(&Crop::IDENTITY), CropEdges::full_frame(0.0));
    }

    fn opened_on_the_fixture(folder: &std::path::Path) -> Editor {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../test-fixtures/batch-transfer/source.dng");
        std::fs::copy(fixture, folder.join("photo.dng")).expect("fixture copies");
        let photo = crate::library::scan(folder)
            .expect("folder lists")
            .remove(0);
        let mut editor = Editor::new(0, photo.clone());
        editor.opened(super::super::Opened::read(&photo).expect("opens"), |_| true);
        editor.set_viewport((640, 480));
        editor.open_crop();
        editor
    }

    /// Selects a preset (one saved edit), then straightens and back, with the preset's
    /// save reported as `failed` while the slider is held.
    fn still_straighten_over_a_save(failed: bool) -> Editor {
        let folder = tempfile::tempdir().expect("temp folder");
        let mut editor = opened_on_the_fixture(folder.path());
        editor.select_aspect(2);
        let saved = editor.saved_generation;
        assert_eq!(
            saved, editor.generation,
            "the preset was handed to the saver"
        );
        editor.press_straighten(3.0);
        if failed {
            let _ = editor.adopt_saved(super::super::save::Saved {
                sidecar: folder.path().join("photo.xmp"),
                generation: saved,
                result: Err("disk full".into()),
            });
        }
        editor.drag_straighten_to(0.0);
        editor.release_crop();
        editor
    }

    #[test]
    fn a_still_gesture_does_not_hide_a_save_that_failed_during_it() {
        let clean = still_straighten_over_a_save(false);
        assert_eq!(clean.saved_generation, clean.generation);
        let owed = still_straighten_over_a_save(true);
        assert_ne!(
            owed.saved_generation, owed.generation,
            "closing must save again"
        );
    }

    #[test]
    fn a_quarter_turned_crop_is_shown_where_the_presentation_puts_it() {
        use raw_core::stages::crop::CropPresentation;
        for (angle, quarters) in [(90.0, 1), (180.0, 2), (270.0, 3), (-90.0, 3)] {
            assert_eq!(quarter_turns(angle), quarters);
            let presented = CropPresentation::new(
                &Crop {
                    angle: angle as f32,
                    ..Crop::IDENTITY
                },
                600,
                400,
            );
            let sideways = quarters % 2 == 1;
            assert_eq!(
                presented.dims,
                if sideways { (400, 600) } else { (600, 400) }
            );
            for (x, y) in [(0.1, 0.2), (0.7, 0.35), (0.25, 0.9)] {
                let point = CropEdges {
                    left: x,
                    right: x,
                    top: y,
                    bottom: y,
                    angle,
                };
                let shown = turned(point, quarters);
                let m = presented.inverse.0;
                let (nx, ny) = (shown.left as f32 * 2.0 - 1.0, shown.top as f32 * 2.0 - 1.0);
                let source = (
                    (m[0] * nx + m[1] * ny + m[2] + 1.0) / 2.0,
                    (m[3] * nx + m[4] * ny + m[5] + 1.0) / 2.0,
                );
                assert!(
                    (f64::from(source.0) - x).abs() < 1e-4
                        && (f64::from(source.1) - y).abs() < 1e-4,
                    "{angle}: ({x}, {y}) shown at ({}, {}) maps back to {source:?}",
                    shown.left,
                    shown.top
                );
                let back = turned(shown, (4 - quarters) % 4);
                assert!((back.left - x).abs() < 1e-12 && (back.top - y).abs() < 1e-12);
            }
        }
        assert_eq!(quarter_turns(3.5), 0);
        assert_eq!(quarter_turns(0.0), 0);
    }

    #[test]
    fn a_sideways_crop_drags_in_the_turned_frame_and_saves_unturned() {
        let folder = tempfile::tempdir().expect("temp folder");
        let mut editor = opened_on_the_fixture(folder.path());
        let unturned = editor.crop_image().expect("open");
        editor.apply_crop(Crop {
            left: 0.0,
            top: 0.0,
            right: 0.5,
            bottom: 1.0,
            angle: 90.0,
        });
        let image = editor.crop_image().expect("open");
        assert_eq!(
            (image.width, image.height),
            (unturned.height, unturned.width)
        );
        let shown = editor.crop_edges().expect("open");
        assert_eq!(
            (shown.left, shown.top, shown.right, shown.bottom),
            (0.0, 0.0, 1.0, 0.5),
            "the photo's left half sits at the top once turned clockwise"
        );
        let stored = editor.stored(CropEdges {
            bottom: 0.25,
            ..shown
        });
        assert_eq!(
            (
                stored.left,
                stored.top,
                stored.right,
                stored.bottom,
                stored.angle
            ),
            (0.0, 0.0, 0.25, 1.0, 90.0)
        );
    }

    #[test]
    fn the_tool_opens_on_free() {
        let tool = CropTool::new();
        assert_eq!(tool.preset().id, "free");
        assert!(tool.held.is_none());
    }
}
