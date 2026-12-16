use std::sync::Arc;

use maple_sidecar::SidecarStore;

use super::*;
use crate::{
    editor::{canvas::Source, history::History, render::Renderer, save::Saver, Session, State},
    library::{MediaKind, Photo},
};

/// An open editor on an empty sidecar, with no canvas: nothing here renders.
fn editor(folder: &tempfile::TempDir) -> Editor {
    let path = folder.path().join("a.jpg");
    let (store, document) = SidecarStore::open(&path).unwrap();
    let photo = Photo {
        path,
        name: "a.jpg".into(),
        kind: MediaKind::Raster,
        modified_ns: 0,
        size: 0,
        sidecar: None,
    };
    let session = Session {
        source: Arc::new(Source {
            raw: None,
            bytes: Arc::default(),
            ext: "jpg".into(),
            display: (1, 1),
        }),
        history: History::new(&document),
        document,
        saver: Saver::start(store, |_| {}),
        renderer: Renderer::start(|| Err("no canvas in tests".into()), |_| true),
        white_balance: None,
        imported_pair: None,
    };
    let mut editor = Editor::new(0, photo);
    editor.state = State::Ready(Box::new(session));
    editor
}

#[test]
fn adding_and_dragging_a_point_is_one_undo_step() {
    let folder = tempfile::tempdir().unwrap();
    let mut editor = editor(&folder);
    editor.press_curve(0.5, 0.5);
    for y in [0.55, 0.6, 0.65] {
        editor.drag_curve(0.5, y);
    }
    editor.end_curve_gesture();
    assert_eq!(
        editor.curve_points(),
        vec![(0.0, 0.0), (0.5, 0.65), (1.0, 1.0)]
    );
    assert!(editor.undo());
    assert!(editor.curve_points().is_empty());
    assert!(!editor.can_undo(), "the whole gesture was one step");
    assert!(editor.redo());
    assert_eq!(editor.curve_points().len(), 3);
}

#[test]
fn a_press_that_moves_nothing_leaves_no_step_and_no_curve() {
    let folder = tempfile::tempdir().unwrap();
    let mut editor = editor(&folder);
    editor.press_curve(0.0, 0.0);
    editor.drag_curve(0.0, 0.0);
    editor.end_curve_gesture();
    assert!(
        editor.curve_points().is_empty(),
        "the bare corners store as empty"
    );
    assert!(!editor.can_undo());
}

#[test]
fn deleting_a_point_is_its_own_step_and_ends_at_the_identity() {
    let folder = tempfile::tempdir().unwrap();
    let mut editor = editor(&folder);
    editor.press_curve(0.25, 0.4);
    editor.end_curve_gesture();
    editor.delete_curve_point(0);
    assert_eq!(editor.curve_points().len(), 3, "an end point stays");
    editor.delete_curve_point(1);
    assert!(editor.curve_points().is_empty());
    assert!(editor.undo());
    assert_eq!(
        editor.curve_points(),
        vec![(0.0, 0.0), (0.25, 0.4), (1.0, 1.0)]
    );
}

#[test]
fn each_family_and_channel_edits_its_own_curve() {
    let folder = tempfile::tempdir().unwrap();
    let mut editor = editor(&folder);
    editor.show_curve(Family::Display, Channel::Green);
    editor.press_curve(0.5, 0.3);
    editor.end_curve_gesture();
    let model = &editor.session().unwrap().document.model;
    assert_eq!(model.display_tone_curve_green.points.len(), 3);
    assert!(model.tone_curve_green.is_identity());
    assert_eq!(edited_curves(model), 1);
    editor.show_curve(Family::Scene, Channel::Green);
    assert!(editor.curve_points().is_empty());
    assert_eq!(editor.curve.selected, None);
}

#[test]
fn a_split_drag_stays_clear_of_its_neighbours_and_is_one_step() {
    let folder = tempfile::tempdir().unwrap();
    let mut editor = editor(&folder);
    editor.curve.held = Some(Held::Split(Control::ParametricShadowSplit));
    for value in [30.0, 40.0, 70.0] {
        editor.set_split(Control::ParametricShadowSplit, value);
    }
    editor.end_curve_gesture();
    assert_eq!(editor.value(Control::ParametricShadowSplit), Some(45.0));
    assert!(editor.undo());
    assert_eq!(editor.value(Control::ParametricShadowSplit), Some(25.0));
    assert!(!editor.can_undo());
}

#[test]
fn a_mode_change_is_one_step() {
    let folder = tempfile::tempdir().unwrap();
    let mut editor = editor(&folder);
    editor.set_curve_mode(ToneCurveMode::RatioPreserving);
    let model = &editor.session().unwrap().document.model;
    assert_eq!(edited_curves(model), 1);
    assert!(editor.undo());
    assert!(!editor.can_undo());
}
