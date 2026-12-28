use super::*;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const SOON: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq)]
enum Seen {
    Upload(u32),
    Asked((u32, u32)),
    Drawn(u32),
    Closed,
}

/// Hands out a picture for each answer on `free`.
struct FakeScreen {
    free: Receiver<Result<(), String>>,
    seen: Sender<Seen>,
}

impl Screen for FakeScreen {
    type Scene = u32;
    type Upload = u32;
    type Frame = ();

    fn upload(&mut self, upload: u32) {
        self.seen.send(Seen::Upload(upload)).unwrap();
    }

    fn next_frame(&mut self, size: (u32, u32)) -> Result<(), String> {
        self.seen.send(Seen::Asked(size)).unwrap();
        self.free.recv().unwrap_or(Err("gone".into()))
    }

    fn draw(&mut self, (): (), scene: &u32) {
        assert!(*scene != PANICS, "a scene that cannot be drawn");
        self.seen.send(Seen::Drawn(*scene)).unwrap();
    }
}

impl Drop for FakeScreen {
    fn drop(&mut self) {
        let _ = self.seen.send(Seen::Closed);
    }
}

const PANICS: u32 = 666;
const SIZE: (u32, u32) = (100, 200);

struct Rig {
    drawing: GridDrawing<FakeScreen>,
    free: Sender<Result<(), String>>,
    seen: Receiver<Seen>,
}

impl Rig {
    fn new() -> Self {
        let (free, theirs) = channel();
        let (seen_by, seen) = channel();
        let screen = FakeScreen {
            free: theirs,
            seen: seen_by,
        };
        Self {
            drawing: GridDrawing::start(screen).unwrap(),
            free,
            seen,
        }
    }

    fn show(&self, uploads: &[u32], scene: Option<u32>) -> Result<(), String> {
        self.drawing.show(&mut uploads.to_vec(), scene, SIZE)
    }

    fn expect(&self, seen: Seen) {
        assert_eq!(self.seen.recv_timeout(SOON), Ok(seen));
    }

    /// Shows `scene` until the error of the one before it comes back.
    fn error_after(&self, scene: u32) -> String {
        let start = Instant::now();
        while start.elapsed() < SOON {
            if let Err(error) = self.show(&[], None) {
                self.show(&[], Some(scene)).unwrap();
                return error;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("no error came back");
    }
}

#[test]
fn a_display_with_no_picture_free_holds_up_nobody_and_gets_the_newest_scene() {
    let rig = Rig::new();
    rig.show(&[], Some(1)).unwrap();
    rig.expect(Seen::Asked(SIZE));
    // The display lets nothing go while a scroll goes on for 100 refreshes.
    for scene in 2..=100 {
        rig.show(&[], Some(scene)).unwrap();
    }
    rig.free.send(Ok(())).unwrap();
    rig.expect(Seen::Drawn(100));
    assert!(rig.seen.recv_timeout(Duration::from_millis(50)).is_err());
}

#[test]
fn a_scene_is_drawn_after_every_upload_it_needs() {
    let rig = Rig::new();
    rig.show(&[1], Some(1)).unwrap();
    rig.expect(Seen::Upload(1));
    rig.expect(Seen::Asked(SIZE));
    rig.show(&[2, 3], Some(2)).unwrap();
    rig.free.send(Ok(())).unwrap();
    rig.expect(Seen::Upload(2));
    rig.expect(Seen::Upload(3));
    rig.expect(Seen::Drawn(2));
}

#[test]
fn an_upload_with_nothing_new_to_draw_asks_for_no_picture() {
    let rig = Rig::new();
    rig.show(&[7], None).unwrap();
    rig.expect(Seen::Upload(7));
    assert!(rig.seen.recv_timeout(Duration::from_millis(50)).is_err());
}

#[test]
fn a_picture_from_before_a_resize_is_not_drawn_into() {
    let rig = Rig::new();
    rig.show(&[], Some(1)).unwrap();
    rig.expect(Seen::Asked(SIZE));
    rig.drawing
        .show(&mut Vec::new(), Some(2), (300, 400))
        .unwrap();
    rig.free.send(Ok(())).unwrap();
    rig.expect(Seen::Asked((300, 400)));
    rig.free.send(Ok(())).unwrap();
    rig.expect(Seen::Drawn(2));
}

#[test]
fn a_failed_frame_is_reported_once_and_drawing_goes_on() {
    let rig = Rig::new();
    rig.show(&[], Some(1)).unwrap();
    rig.expect(Seen::Asked(SIZE));
    rig.free.send(Err("lost".into())).unwrap();
    assert_eq!(rig.error_after(2), "lost");
    rig.expect(Seen::Asked(SIZE));
    rig.free.send(Ok(())).unwrap();
    rig.expect(Seen::Drawn(2));
    rig.show(&[], None).unwrap();
}

#[test]
fn a_panic_while_drawing_does_not_end_the_grid() {
    let rig = Rig::new();
    rig.show(&[], Some(PANICS)).unwrap();
    rig.expect(Seen::Asked(SIZE));
    rig.free.send(Ok(())).unwrap();
    assert_eq!(rig.error_after(3), "drawing panicked");
    rig.expect(Seen::Asked(SIZE));
    rig.free.send(Ok(())).unwrap();
    rig.expect(Seen::Drawn(3));
}

#[test]
fn closing_does_not_wait_for_the_display() {
    let rig = Rig::new();
    rig.show(&[], Some(1)).unwrap();
    rig.expect(Seen::Asked(SIZE));
    let Rig {
        drawing,
        free,
        seen,
    } = rig;
    drop(drawing);
    // Reached although the thread still waits; it ends when the wait does.
    free.send(Ok(())).unwrap();
    assert_eq!(seen.recv_timeout(SOON), Ok(Seen::Closed));
}
