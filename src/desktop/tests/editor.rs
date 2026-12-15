//! The editor without a window: a slider tick develops a frame and the edit lands
//! in the photo's XMP sidecar, the original untouched.
use std::{path::Path, sync::mpsc, time::Duration};

use maple_desktop::{
    editor::{render::Delivered, Editor, Event, Opened},
    library,
};
use maple_sidecar::controls::Control;

const FIXTURE: &str = "../../test-fixtures/batch-transfer/source.dng";

#[test]
fn a_slider_tick_develops_and_saves_to_the_sidecar() {
    let folder = tempfile::tempdir().expect("temp folder");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    let raw = folder.path().join("photo.dng");
    std::fs::copy(&original, &raw).expect("fixture copies");
    let photo = library::scan(folder.path())
        .expect("folder lists")
        .into_iter()
        .next()
        .expect("the photo is listed");

    let (send, events) = mpsc::channel();
    let mut editor = Editor::new(0, photo.clone());
    editor.opened(Opened::read(&photo).expect("photo opens"), move |event| {
        send.send(event).is_ok()
    });
    editor.set_viewport((640, 480));
    editor.set(Control::Exposure, 1.0);
    assert_eq!(editor.value(Control::Exposure), Some(1.0));

    let frame = std::iter::from_fn(|| events.recv_timeout(Duration::from_secs(60)).ok())
        .find_map(|event| match event {
            Event::Frame(Delivered::Frame(frame)) => Some(frame),
            _ => None,
        })
        .expect("a frame is developed");
    assert!(frame.size.0 > 0 && frame.size.1 > 0);

    assert!(editor.close(), "the save finishes");
    let sidecar = photo.sidecar_target().expect("a sidecar path");
    let xmp = std::fs::read_to_string(&sidecar).expect("the sidecar is written");
    assert!(xmp.contains("Exposure2012=\"1\""), "{xmp}");
    assert_eq!(
        std::fs::read(&raw).expect("raw reads"),
        std::fs::read(&original).expect("fixture reads"),
        "the original is untouched"
    );
}
