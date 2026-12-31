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
                (f64::from(source.0) - x).abs() < 1e-4 && (f64::from(source.1) - y).abs() < 1e-4,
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
fn reset_crop_clears_a_quarter_turn_and_restores_straighten() {
    let folder = tempfile::tempdir().expect("temp folder");
    let mut editor = opened_on_the_fixture(folder.path());
    for angle in [90.0, 180.0, 270.0, -90.0] {
        editor.apply_crop(Crop {
            angle,
            ..Crop::IDENTITY
        });
        editor.select_aspect(2);
        assert!(!editor.can_straighten(), "{angle} disables straighten");
        assert!(
            editor.can_reset_crop(),
            "{angle} still offers reset while straighten is disabled"
        );
        editor.reset_crop();
        assert_eq!(
            editor.session().expect("open").document.model.crop,
            Crop::IDENTITY,
            "{angle}: reset returns to the full, unturned frame"
        );
        assert!(editor.can_straighten(), "reset restores straighten");
        assert!(
            editor.crop.as_ref().is_some_and(|tool| tool.aspect == 0),
            "reset returns to the Free preset"
        );
        assert!(!editor.can_reset_crop(), "nothing left to reset");
        let generation = editor.generation;
        editor.reset_crop();
        assert_eq!(
            editor.generation, generation,
            "a second reset is a no-op and saves nothing"
        );
    }
    // Ordinary straighten is untouched by the quarter-turn guard.
    editor.apply_crop(Crop {
        angle: 3.5,
        ..Crop::IDENTITY
    });
    assert!(editor.can_straighten());
    assert!(editor.can_reset_crop());
    editor.reset_crop();
    assert_eq!(
        editor.session().expect("open").document.model.crop,
        Crop::IDENTITY
    );
}

#[test]
fn straighten_gestures_are_refused_while_quarter_turned() {
    let folder = tempfile::tempdir().expect("temp folder");
    let mut editor = opened_on_the_fixture(folder.path());
    for angle in [90.0, 180.0, 270.0, -90.0, 450.0] {
        editor.apply_crop(Crop {
            angle,
            ..Crop::IDENTITY
        });
        assert!(!editor.can_straighten(), "{angle} disables straighten");
        assert_eq!(editor.crop_held(), None, "{angle} holds no gesture");
        let generation = editor.generation;
        editor.press_straighten(10.0);
        assert_eq!(
            editor.crop_held(),
            None,
            "{angle}: a press must not start a straighten gesture"
        );
        editor.drag_straighten_to(20.0);
        let crop = editor.session().expect("open").document.model.crop;
        assert_eq!(
            crop,
            Crop {
                angle,
                ..Crop::IDENTITY
            },
            "{angle}: refused gestures leave the crop and its turn untouched"
        );
        assert_eq!(
            editor.generation, generation,
            "{angle}: refused gestures save nothing"
        );
    }
    // Angles that are not exact quarter turns keep straightening available.
    for angle in [0.0, 3.5, -3.5, 45.0, 89.0, 360.0] {
        editor.apply_crop(Crop {
            angle,
            ..Crop::IDENTITY
        });
        assert!(editor.can_straighten(), "{angle} is not a quarter turn");
    }
}

#[test]
fn ordinary_straighten_still_moves_the_angle_and_clamps_to_the_limit() {
    let folder = tempfile::tempdir().expect("temp folder");
    let mut editor = opened_on_the_fixture(folder.path());
    assert!(editor.can_straighten());
    editor.drag_straighten_to(10.0);
    assert_eq!(
        editor.session().expect("open").document.model.crop,
        Crop::IDENTITY,
        "a drag without a press changes nothing"
    );
    editor.press_straighten(3.0);
    assert_eq!(editor.crop_held(), Some(Held::Straighten));
    let angle = |editor: &Editor| editor.session().expect("open").document.model.crop.angle;
    assert_eq!(angle(&editor), 3.0);
    editor.drag_straighten_to(60.0);
    assert_eq!(angle(&editor), STRAIGHTEN_LIMIT as f32);
    editor.drag_straighten_to(-60.0);
    assert_eq!(angle(&editor), -STRAIGHTEN_LIMIT as f32);
    editor.release_crop();
    assert_eq!(editor.crop_held(), None);
    assert_eq!(angle(&editor), -STRAIGHTEN_LIMIT as f32);
}

#[test]
fn the_tool_opens_on_free() {
    let tool = CropTool::new();
    assert_eq!(tool.preset().id, "free");
    assert!(tool.held.is_none());
}
