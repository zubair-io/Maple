//! The editor without a window: a slider tick develops a frame and the edit lands
//! in the photo's XMP sidecar, the original untouched.
use std::{path::Path, sync::mpsc, time::Duration};

use maple_desktop::{
    editor::{
        render::{Delivered, WorkersDone},
        Closing, Editor, Event, Opened,
    },
    library,
};
use maple_sidecar::controls::{Control, Group};

const FIXTURE: &str = "../../test-fixtures/batch-transfer/source.dng";

#[test]
fn a_slider_tick_develops_and_saves_to_the_sidecar() {
    let _done = WorkersDone(Duration::from_secs(60));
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
    editor.set(Control::Richness, -100.0);
    assert_eq!(editor.value(Control::Richness), Some(-100.0));
    assert_eq!(editor.edited_in(Group::Color), 1);

    let frame = std::iter::from_fn(|| events.recv_timeout(Duration::from_secs(60)).ok())
        .find_map(|event| match event {
            Event::Frame(Delivered::Frame(frame)) => Some(frame),
            _ => None,
        })
        .expect("a frame is developed");
    assert!(frame.size.0 > 0 && frame.size.1 > 0);

    assert!(
        matches!(editor.close(), Closing::Done(Some((_, true)))),
        "the save finishes with the edit"
    );
    let sidecar = photo.sidecar_target().expect("a sidecar path");
    let xmp = std::fs::read_to_string(&sidecar).expect("the sidecar is written");
    assert!(xmp.contains("Exposure2012=\"1\""), "{xmp}");
    assert!(xmp.contains("papp:Richness=\"-100\""), "{xmp}");
    assert_eq!(
        std::fs::read(&raw).expect("raw reads"),
        std::fs::read(&original).expect("fixture reads"),
        "the original is untouched"
    );
}

#[test]
fn an_hsl_band_edit_develops_and_saves_its_own_key() {
    let _done = WorkersDone(Duration::from_secs(60));
    let folder = tempfile::tempdir().expect("temp folder");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    std::fs::copy(&original, folder.path().join("photo.dng")).expect("fixture copies");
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
    editor.set(Control::SaturationBlue, -60.0);
    editor.set(Control::LuminanceBlue, 25.0);
    assert_eq!(editor.edited_in(Group::Color), 2);
    assert_eq!(editor.edited_in(Group::Light), 0);

    std::iter::from_fn(|| events.recv_timeout(Duration::from_secs(60)).ok())
        .find(|event| matches!(event, Event::Frame(Delivered::Frame(_))))
        .expect("a frame is developed");
    assert!(matches!(editor.close(), Closing::Done(Some((_, true)))));
    let xmp = std::fs::read_to_string(photo.sidecar_target().expect("a sidecar path"))
        .expect("the sidecar is written");
    assert!(xmp.contains("SaturationAdjustmentBlue=\"-60\""), "{xmp}");
    assert!(xmp.contains("LuminanceAdjustmentBlue=\"25\""), "{xmp}");
    assert!(!xmp.contains("SaturationAdjustmentRed=\"-60\""), "{xmp}");
}

#[cfg(unix)]
#[test]
fn a_save_that_fails_keeps_the_edit_until_a_retry_lands() {
    let _done = WorkersDone(Duration::from_secs(60));
    use std::os::unix::fs::PermissionsExt;

    let folder = tempfile::tempdir().expect("temp folder");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    std::fs::copy(&original, folder.path().join("photo.dng")).expect("fixture copies");
    let photo = library::scan(folder.path())
        .expect("folder lists")
        .into_iter()
        .next()
        .expect("the photo is listed");
    let mut editor = Editor::new(0, photo.clone());
    editor.opened(Opened::read(&photo).expect("photo opens"), |_| true);
    let sidecar = photo.sidecar_target().expect("a sidecar path");
    let permissions = |mode| {
        std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(mode))
            .expect("folder permissions change")
    };

    permissions(0o555);
    if std::fs::write(folder.path().join("probe"), b"").is_ok() {
        permissions(0o755);
        eprintln!("skipping: a read-only folder is still writable here (running as root)");
        return;
    }
    editor.set(Control::Exposure, 1.0);
    let failed = editor.close();
    permissions(0o755);
    assert!(matches!(failed, Closing::Failed(_)), "{failed:?}");
    assert!(editor.close_failed);
    let shown = editor.error.clone().unwrap_or_default();
    assert!(shown.starts_with("Couldn't save"), "{shown}");
    assert_eq!(
        editor.value(Control::Exposure),
        Some(1.0),
        "the edit is kept"
    );
    assert!(!sidecar.exists());

    assert!(matches!(editor.close(), Closing::Done(Some((_, true)))));
    assert!(!editor.close_failed);
    let xmp = std::fs::read_to_string(&sidecar).expect("the retry writes the sidecar");
    assert!(xmp.contains("Exposure2012=\"1\""), "{xmp}");
}
