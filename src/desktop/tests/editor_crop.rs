//! The crop tool without a window: each gesture, preset and reset is one undo step,
//! a gesture that changes nothing leaves no step and no save, even on close, and the
//! crop reaches the photo's XMP sidecar through the canonical `crs:Crop*` keys.
use std::{path::Path, time::Duration};

use maple_desktop::{
    editor::{crop::Held, render::WorkersDone, Closing, Editor, Opened},
    library::{self, Photo},
};
use raw_core::canvas::{fit_footprint, CropHandle, Point, Size};

const FIXTURE: &str = "../../test-fixtures/batch-transfer/source.dng";
const OVERLAY: Size = Size::new(1600.0, 400.0);

fn opened(folder: &Path) -> (Editor, Photo) {
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    std::fs::copy(&original, folder.join("photo.dng")).expect("fixture copies");
    let photo = library::scan(folder)
        .expect("folder lists")
        .into_iter()
        .next()
        .expect("the photo is listed");
    let mut editor = Editor::new(0, photo.clone());
    editor.opened(Opened::read(&photo).expect("photo opens"), |_| true);
    editor.set_viewport((640, 480));
    editor.open_crop();
    (editor, photo)
}

/// The photo's corner, in overlay points.
fn bottom_right(editor: &Editor) -> Point {
    let footprint = fit_footprint(OVERLAY, editor.crop_image().expect("open"));
    Point::new(footprint.max_x(), footprint.max_y())
}

fn centre(editor: &Editor) -> Point {
    let footprint = fit_footprint(OVERLAY, editor.crop_image().expect("open"));
    Point::new(
        footprint.x + footprint.width / 2.0,
        footprint.y + footprint.height / 2.0,
    )
}

fn drag(editor: &mut Editor, from: Point, to: &[Point]) {
    assert!(
        editor.press_crop(from, OVERLAY),
        "the press lands on the crop"
    );
    for point in to {
        editor.drag_crop_to(*point, OVERLAY);
    }
    editor.release_crop();
}

#[test]
fn a_handle_drag_is_one_undo_step_and_a_still_gesture_is_none() {
    let _done = WorkersDone(Duration::from_secs(60));
    let folder = tempfile::tempdir().expect("temp folder");
    let (mut editor, photo) = opened(folder.path());
    let sidecar = photo.sidecar_target().expect("a sidecar path");
    assert!(editor.cropping());
    assert!(
        !editor.press_crop(Point::new(1.0, OVERLAY.height / 2.0), OVERLAY),
        "a press outside every handle does nothing"
    );

    let corner = bottom_right(&editor);
    drag(&mut editor, corner, &[]);
    let middle = centre(&editor);
    drag(&mut editor, corner, &[middle, corner]);
    editor.press_straighten(6.0);
    editor.drag_straighten_to(0.0);
    editor.release_crop();
    assert!(!editor.can_undo(), "gestures that end where they began");
    assert!(!sidecar.exists(), "and nothing was saved");
    assert_eq!(
        editor.close(),
        Closing::Done(None),
        "closing writes nothing"
    );
    assert!(!sidecar.exists());

    assert!(editor.press_crop(corner, OVERLAY));
    assert!(matches!(
        editor.crop_held(),
        Some(Held::Handle {
            handle: CropHandle::BottomRight,
            ..
        })
    ));
    editor.drag_crop_to(middle, OVERLAY);
    editor.drag_crop_to(Point::new(middle.x + 40.0, middle.y + 30.0), OVERLAY);
    editor.release_crop();
    let cropped = editor.crop_edges().expect("open");
    assert!(cropped.right < 1.0 && cropped.bottom < 1.0);
    assert!(editor.undo(), "one step");
    assert_eq!(editor.crop_edges().map(|edges| edges.right), Some(1.0));
    assert!(!editor.can_undo(), "only one");
    assert!(editor.redo());
    assert_eq!(editor.crop_edges(), Some(cropped));

    let inside = Point::new(middle.x - 50.0, middle.y - 50.0);
    drag(
        &mut editor,
        inside,
        &[Point::new(inside.x + 60.0, inside.y)],
    );
    let moved = editor.crop_edges().expect("open");
    assert!(moved.left > cropped.left);
    assert!(((moved.right - moved.left) - (cropped.right - cropped.left)).abs() < 1e-6);
    assert!(editor.undo());
    assert_eq!(editor.crop_edges(), Some(cropped), "the move was one step");
}

#[test]
fn presets_straighten_and_reset_each_make_one_step() {
    let _done = WorkersDone(Duration::from_secs(60));
    let folder = tempfile::tempdir().expect("temp folder");
    let (mut editor, _) = opened(folder.path());
    let image = editor.crop_image().expect("open");

    editor.select_aspect(0);
    assert!(!editor.can_undo(), "Free only unlocks");
    editor.select_aspect(2);
    let square = editor.crop_edges().expect("open");
    let ratio =
        (square.right - square.left) * image.width / ((square.bottom - square.top) * image.height);
    assert!((ratio - 1.0).abs() < 1e-3, "{ratio}");
    assert_eq!(
        editor.crop.as_ref().map(|tool| tool.preset().id),
        Some("square")
    );
    assert!(editor.undo());
    assert!(!editor.can_undo(), "the preset was one step");
    assert!(editor.redo());

    editor.press_straighten(2.0);
    editor.drag_straighten_to(5.0);
    editor.drag_straighten_to(7.5);
    editor.release_crop();
    assert_eq!(editor.crop_edges().map(|edges| edges.angle), Some(7.5));
    assert!(editor.undo());
    assert_eq!(
        editor.crop_edges(),
        Some(square),
        "the straighten was one step"
    );
    assert!(editor.redo());

    editor.reset_crop();
    assert!(!editor.can_reset_crop());
    assert_eq!(
        editor.crop.as_ref().map(|tool| tool.preset().id),
        Some("free")
    );
    assert!(editor.undo());
    assert_eq!(editor.crop_edges().map(|edges| edges.angle), Some(7.5));
}

#[test]
fn the_crop_reaches_the_sidecar_and_resetting_it_removes_the_keys() {
    let _done = WorkersDone(Duration::from_secs(60));
    let folder = tempfile::tempdir().expect("temp folder");
    let (mut editor, photo) = opened(folder.path());
    let sidecar = photo.sidecar_target().expect("a sidecar path");
    editor.select_aspect(5);
    editor.press_straighten(-3.2);
    editor.release_crop();
    let expected = editor.crop_edges().expect("open");
    editor.close_crop();
    assert!(!editor.cropping());

    assert!(matches!(editor.close(), Closing::Done(Some((_, true)))));
    let xmp = std::fs::read_to_string(&sidecar).expect("the sidecar is written");
    for key in [
        "crs:HasCrop",
        "crs:CropTop",
        "crs:CropRight",
        "crs:CropAngle",
    ] {
        assert!(xmp.contains(key), "{key} in {xmp}");
    }
    let read = raw_core::xmp::parse(&xmp).expect("the render parser reads it");
    assert_eq!(f64::from(read.crop.angle), expected.angle);
    assert_eq!(f64::from(read.crop.top), expected.top);
    assert_eq!(f64::from(read.crop.right), expected.right);

    editor.open_crop();
    editor.reset_crop();
    assert!(matches!(editor.close(), Closing::Done(Some(_))));
    let cleared = std::fs::read_to_string(&sidecar).expect("the sidecar is written");
    assert!(!cleared.contains("crs:Crop"), "{cleared}");
    assert!(!cleared.contains("crs:HasCrop"), "{cleared}");
}

#[test]
fn opening_and_closing_the_tool_writes_nothing() {
    let _done = WorkersDone(Duration::from_secs(60));
    let folder = tempfile::tempdir().expect("temp folder");
    let (mut editor, photo) = opened(folder.path());
    editor.select_aspect(0);
    editor.close_crop();
    assert!(matches!(editor.close(), Closing::Done(None)));
    assert!(!photo.sidecar_target().expect("a sidecar path").exists());
}

#[test]
fn a_press_while_a_gesture_is_open_ends_it_as_its_own_step() {
    let _done = WorkersDone(Duration::from_secs(60));
    let folder = tempfile::tempdir().expect("temp folder");
    let (mut editor, _) = opened(folder.path());
    editor.press_straighten(4.0);
    let corner = bottom_right(&editor);
    let middle = centre(&editor);
    assert!(editor.press_crop(corner, OVERLAY), "its release was missed");
    editor.drag_crop_to(middle, OVERLAY);
    editor.release_crop();
    let both = editor.crop_edges().expect("open");
    assert_eq!(both.angle, 4.0);
    assert!(both.right < 1.0);
    assert!(editor.undo());
    let straightened = editor.crop_edges().expect("open");
    assert_eq!((straightened.angle, straightened.right), (4.0, 1.0));
    assert!(editor.undo());
    assert_eq!(editor.crop_edges().map(|edges| edges.angle), Some(0.0));
    assert!(!editor.can_undo(), "two gestures, two steps");
}

#[test]
fn a_press_just_outside_an_edge_that_fills_the_overlay_grabs_it() {
    let _done = WorkersDone(Duration::from_secs(60));
    let folder = tempfile::tempdir().expect("temp folder");
    let (mut editor, _) = opened(folder.path());
    let footprint = fit_footprint(OVERLAY, editor.crop_image().expect("open"));
    assert_eq!(footprint.y, 0.0, "the photo fills the overlay's height");
    let above = |by: f64| Point::new(footprint.x + footprint.width / 2.0, footprint.y - by);
    assert!(editor.press_crop(above(10.0), OVERLAY));
    assert!(matches!(
        editor.crop_held(),
        Some(Held::Handle {
            handle: CropHandle::Top,
            ..
        })
    ));
    editor.release_crop();
    assert!(
        !editor.press_crop(above(20.0), OVERLAY),
        "past the grab radius"
    );
}
