//! Draws a grid's scenes on a thread of its own.
//!
//! Asking a display for the next picture to draw into can take a whole
//! refresh, or two, when every picture is still on its way to the screen. On
//! the host's main thread that wait held up scrolling, and leaving refreshes
//! out to avoid it showed fewer frames. Here only this thread waits: the host
//! hands over its newest scene and goes on, and when a picture comes free the
//! newest scene is drawn into it at once.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Where scenes end up: a window's surface, or a stand-in under test.
pub(crate) trait Screen: Send + 'static {
    type Scene: Send;
    type Upload: Send;
    type Frame;

    /// Puts one tile's pixels where the scenes after it look for them.
    fn upload(&mut self, upload: Self::Upload);
    /// Waits for a picture to draw into, `size` pixels large.
    fn next_frame(&mut self, size: (u32, u32)) -> Result<Self::Frame, String>;
    fn draw(&mut self, frame: Self::Frame, scene: &Self::Scene);
}

struct Work<S: Screen> {
    /// In the order the host made them; every one comes before `scene`.
    uploads: Vec<S::Upload>,
    scene: Option<S::Scene>,
    size: (u32, u32),
    error: Option<String>,
    is_closed: bool,
}

struct Shared<S: Screen> {
    work: Mutex<Work<S>>,
    changed: Condvar,
}

impl<S: Screen> Shared<S> {
    fn lock(&self) -> MutexGuard<'_, Work<S>> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The host's end. Dropping it ends the thread, which finishes the frame it is
/// waiting for by itself, so closing a grid never waits for the display.
pub(crate) struct GridDrawing<S: Screen> {
    shared: Arc<Shared<S>>,
}

impl<S: Screen> GridDrawing<S> {
    pub(crate) fn start(screen: S) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            work: Mutex::new(Work {
                uploads: Vec::new(),
                scene: None,
                size: (1, 1),
                error: None,
                is_closed: false,
            }),
            changed: Condvar::new(),
        });
        let theirs = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("maple-grid".into())
            .spawn(move || {
                run_with_the_display();
                run(&theirs, screen);
            })
            .map_err(|error| format!("grid thread: {error}"))?;
        Ok(Self { shared })
    }

    /// Hands over what changed since the last call, emptying `uploads`. A
    /// scene that has not been drawn yet is replaced. Returns what went wrong
    /// since the last call; the scene it happened to has to be shown again.
    pub(crate) fn show(
        &self,
        uploads: &mut Vec<S::Upload>,
        scene: Option<S::Scene>,
        size: (u32, u32),
    ) -> Result<(), String> {
        let mut work = self.shared.lock();
        let has_news = !uploads.is_empty() || scene.is_some();
        work.uploads.append(uploads);
        if scene.is_some() {
            work.scene = scene;
        }
        work.size = size;
        let error = work.error.take();
        drop(work);
        if has_news {
            self.shared.changed.notify_one();
        }
        error.map_or(Ok(()), Err)
    }
}

impl<S: Screen> Drop for GridDrawing<S> {
    fn drop(&mut self) {
        self.shared.lock().is_closed = true;
        self.shared.changed.notify_one();
    }
}

fn run<S: Screen>(shared: &Shared<S>, mut screen: S) {
    loop {
        let (uploads, size, has_scene) = {
            let mut work = shared.lock();
            while !work.is_closed && work.uploads.is_empty() && work.scene.is_none() {
                work = shared
                    .changed
                    .wait(work)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if work.is_closed {
                return;
            }
            let has_scene = work.scene.is_some();
            (std::mem::take(&mut work.uploads), work.size, has_scene)
        };
        let step = catch_unwind(AssertUnwindSafe(|| {
            uploads.into_iter().for_each(|upload| screen.upload(upload));
            if has_scene {
                draw_newest(shared, &mut screen, size)
            } else {
                Ok(())
            }
        }));
        let error = match step {
            Ok(Ok(())) => continue,
            Ok(Err(error)) => error,
            Err(_) => "drawing panicked".to_owned(),
        };
        let mut work = shared.lock();
        // The host shows it again, at the pace of its display.
        work.scene = None;
        work.error = Some(error);
    }
}

/// Draws the newest scene there is once the wait for a picture is over.
fn draw_newest<S: Screen>(
    shared: &Shared<S>,
    screen: &mut S,
    size: (u32, u32),
) -> Result<(), String> {
    let frame = screen.next_frame(size)?;
    let mut work = shared.lock();
    if work.is_closed || work.size != size {
        // Resized while waiting: this picture is no longer the right size.
        return Ok(());
    }
    let uploads = std::mem::take(&mut work.uploads);
    let scene = work.scene.take();
    drop(work);
    uploads.into_iter().for_each(|upload| screen.upload(upload));
    if let Some(scene) = scene {
        screen.draw(frame, &scene);
    }
    Ok(())
}

/// Keeps the thumbnails being decoded from holding up the drawing.
fn run_with_the_display() {
    extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
    }
    const USER_INTERACTIVE: u32 = 0x21;
    // SAFETY: changes only the calling thread's own priority.
    unsafe { pthread_set_qos_class_self_np(USER_INTERACTIVE, 0) };
}

#[cfg(test)]
#[path = "grid_drawing_tests.rs"]
mod tests;
