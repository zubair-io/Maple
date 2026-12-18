//! The editor's render worker. The UI posts the newest edit; the worker develops
//! only the latest (an older request still waiting is replaced, one in flight is
//! cancelled), renders drag ticks in the fast phase, and renders the refine phase
//! once no tick has arrived for `REFINE_AFTER`, as the Mac app does. A request
//! posted in the refine phase (opening a photo) renders sharp at once. Once a
//! refine frame is up, the idle worker warms the canvas for the next drag.
use std::{
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::{Duration, Instant},
};

use raw_gpu::CancelToken;

use super::canvas::{EditorCanvas, Frame, Phase, Request};

pub const REFINE_AFTER: Duration = Duration::from_millis(150);

pub enum Delivered {
    Frame(Frame),
    Failed(String),
}

#[derive(Default)]
struct Pending {
    latest: Option<Request>,
    cancel: Option<CancelToken>,
    closed: bool,
}

#[derive(Default)]
struct Mailbox {
    pending: Mutex<Pending>,
    posted: Condvar,
}

impl Mailbox {
    fn lock(&self) -> std::sync::MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Workers that have not yet let go of the GPU, a stopped one included.
static WORKING: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

struct Working;

impl Working {
    fn begin() -> Self {
        *WORKING.0.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Self
    }
}

impl Drop for Working {
    fn drop(&mut self) {
        *WORKING.0.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        WORKING.1.notify_all();
    }
}

/// Waits, on drop, up to its time for every worker to finish. A worker still inside the
/// graphics driver when the process exits crashes in the driver's own teardown, and
/// the exit handlers are too late to wait in: the driver's run first (#6636). Declare
/// it before the editors it waits for.
pub struct WorkersDone(pub Duration);

impl Drop for WorkersDone {
    fn drop(&mut self) {
        let working = WORKING.0.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = WORKING
            .1
            .wait_timeout_while(working, self.0, |working| *working > 0);
    }
}

/// Dropping the handle stops the worker after its current frame.
pub struct Renderer {
    mailbox: Arc<Mailbox>,
}

impl Renderer {
    pub fn start(
        open: impl FnOnce() -> Result<Box<dyn EditorCanvas>, String> + Send + 'static,
        delivered: impl Fn(Delivered) -> bool + Send + 'static,
    ) -> Self {
        let mailbox = Arc::new(Mailbox::default());
        let worker = mailbox.clone();
        let working = Working::begin();
        let _ = std::thread::Builder::new()
            .name("maple-editor-render".into())
            .spawn(move || {
                let _working = working;
                if let Err(error) = open().and_then(|canvas| run(canvas, &worker, &delivered)) {
                    delivered(Delivered::Failed(error));
                }
            });
        Self { mailbox }
    }

    /// Replaces whatever the worker has not started, and cancels what it has.
    pub fn post(&self, request: Request) {
        let mut pending = self.mailbox.lock();
        if let Some(cancel) = pending.cancel.take() {
            cancel.cancel();
        }
        pending.latest = Some(request);
        self.mailbox.posted.notify_one();
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let mut pending = self.mailbox.lock();
        pending.closed = true;
        if let Some(cancel) = pending.cancel.take() {
            cancel.cancel();
        }
        self.mailbox.posted.notify_one();
    }
}

enum Next {
    Render(Box<Request>, CancelToken),
    Refine(CancelToken),
    Warm(CancelToken),
    Collect,
    Stop,
}

/// What the worker does next: a posted request, the refine pass once it is due,
/// collecting a frame still in flight, or warming for the next drag; otherwise it
/// sleeps until one of those.
fn next(mailbox: &Mailbox, refine_due: Option<Instant>, in_flight: bool, warm: bool) -> Next {
    let mut pending = mailbox.lock();
    loop {
        if pending.closed {
            return Next::Stop;
        }
        if let Some(request) = pending.latest.take() {
            let cancel = CancelToken::new();
            pending.cancel = Some(cancel.clone());
            return Next::Render(Box::new(request), cancel);
        }
        if in_flight {
            return Next::Collect;
        }
        if warm && refine_due.is_none() {
            let cancel = CancelToken::new();
            pending.cancel = Some(cancel.clone());
            return Next::Warm(cancel);
        }
        pending = match refine_due {
            Some(due) if due <= Instant::now() => {
                let cancel = CancelToken::new();
                pending.cancel = Some(cancel.clone());
                return Next::Refine(cancel);
            }
            Some(due) => {
                mailbox
                    .posted
                    .wait_timeout(pending, due - Instant::now())
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
            None => mailbox
                .posted
                .wait(pending)
                .unwrap_or_else(PoisonError::into_inner),
        };
    }
}

/// A failed tick is reported and the worker carries on, so the next slider move can
/// still render.
fn run(
    mut canvas: Box<dyn EditorCanvas>,
    mailbox: &Mailbox,
    delivered: &impl Fn(Delivered) -> bool,
) -> Result<(), String> {
    let mut last: Option<Request> = None;
    let mut refine_due = None;
    let mut in_flight = false;
    let mut warm = false;
    loop {
        let submitted = match next(mailbox, refine_due, in_flight, warm) {
            Next::Stop => return Ok(()),
            Next::Render(request, cancel) => {
                let request = *request;
                // Opening renders sharp at once; a drag tick renders fast, then refines.
                refine_due = (request.phase == Phase::Fast).then(|| Instant::now() + REFINE_AFTER);
                warm = request.phase == Phase::Refine;
                let submitted = canvas.submit(&request, &cancel);
                last = Some(request);
                submitted
            }
            Next::Refine(cancel) => {
                refine_due = None;
                warm = true;
                last.as_ref().map_or(Ok(false), |request| {
                    // Timed from here: the wait before a refine is the debounce, not latency.
                    let refine = Request {
                        phase: Phase::Refine,
                        issued: Instant::now(),
                        ..request.clone()
                    };
                    canvas.submit(&refine, &cancel)
                })
            }
            Next::Warm(cancel) => {
                warm = false;
                if let Some(request) = last.as_ref() {
                    let fast = Request {
                        phase: Phase::Fast,
                        ..request.clone()
                    };
                    if let Err(error) = canvas.warm(&fast, &cancel) {
                        crate::diag::log(format!("editor: warm: {error}"));
                    }
                }
                continue;
            }
            Next::Collect => Ok(false),
        };
        match submitted {
            Ok(submitted) => in_flight |= submitted,
            Err(error) => {
                if !delivered(Delivered::Failed(error)) {
                    return Ok(());
                }
            }
        }
        // Wait for the frame only when no newer request is waiting to overlap it.
        let idle = mailbox.lock().latest.is_none();
        let collected = match canvas.finished(idle) {
            Ok(Some(frame)) => delivered(Delivered::Frame(frame)),
            Ok(None) => true,
            Err(error) => delivered(Delivered::Failed(error)),
        };
        if !collected {
            return Ok(());
        }
        in_flight = !idle && in_flight;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use futures::StreamExt;

    use super::*;
    use crate::editor::canvas::FrameTimes;

    /// Develops instantly and reports each submit to the test.
    struct Recording {
        submitted: mpsc::Sender<(Phase, u64)>,
        done: Vec<Frame>,
    }

    impl EditorCanvas for Recording {
        fn submit(&mut self, request: &Request, _: &CancelToken) -> Result<bool, String> {
            let _ = self.submitted.send((request.phase, request.generation));
            if request.generation == FAILS {
                return Err("develop failed".into());
            }
            self.done.push(Frame::from_bgra(
                vec![0; 4],
                (1, 1),
                request,
                FrameTimes::default(),
            )?);
            Ok(true)
        }

        fn finished(&mut self, _: bool) -> Result<Option<Frame>, String> {
            Ok(self.done.drain(..).next_back())
        }

        fn warm(&mut self, request: &Request, _: &CancelToken) -> Result<(), String> {
            let _ = self.submitted.send((request.phase, WARMED));
            Ok(())
        }
    }

    /// Marks a warm in the test's log, in place of a generation.
    const WARMED: u64 = u64::MAX;

    const FAILS: u64 = 99;

    fn request(generation: u64) -> Request {
        Request {
            model: Default::default(),
            viewport: (100, 100),
            phase: Phase::Fast,
            generation,
            issued: Instant::now(),
        }
    }

    #[test]
    fn a_tick_renders_fast_then_refines_once_ticks_stop() {
        let (submitted, log) = mpsc::channel();
        let (delivered, mut frames) = futures::channel::mpsc::unbounded();
        let renderer = Renderer::start(
            move || {
                Ok(Box::new(Recording {
                    submitted,
                    done: Vec::new(),
                }))
            },
            move |frame| delivered.unbounded_send(frame).is_ok(),
        );
        renderer.post(request(1));
        let wait = Duration::from_secs(5);
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Fast, 1));
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Refine, 1));
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Fast, WARMED));
        renderer.post(request(2));
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Fast, 2));
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Refine, 2));
        drop(renderer);
        let phases: Vec<_> = futures::executor::block_on(frames.by_ref().take(4).collect());
        assert!(matches!(
            phases.last(),
            Some(Delivered::Frame(Frame {
                phase: Phase::Refine,
                generation: 2,
                ..
            }))
        ));
    }

    #[test]
    fn opening_renders_sharp_at_once_then_warms_for_the_first_drag() {
        let (submitted, log) = mpsc::channel();
        let renderer = Renderer::start(
            move || {
                Ok(Box::new(Recording {
                    submitted,
                    done: Vec::new(),
                }))
            },
            |_| true,
        );
        renderer.post(Request {
            phase: Phase::Refine,
            ..request(1)
        });
        let wait = Duration::from_secs(5);
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Refine, 1));
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Fast, WARMED));
        renderer.post(request(2));
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Fast, 2));
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Refine, 2));
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Fast, WARMED));
    }

    #[test]
    fn requests_posted_while_the_worker_is_busy_collapse_to_the_latest() {
        let mailbox = Mailbox::default();
        let first = request(1);
        mailbox.lock().latest = Some(first);
        let Next::Render(_, cancel) = next(&mailbox, None, false, false) else {
            panic!("a posted request renders");
        };
        let renderer = Renderer {
            mailbox: Arc::new(mailbox),
        };
        renderer.mailbox.lock().cancel = Some(cancel.clone());
        renderer.post(request(2));
        renderer.post(request(3));
        assert!(cancel.is_cancelled(), "the request in flight is cancelled");
        let Next::Render(latest, _) = next(&renderer.mailbox, None, false, false) else {
            panic!("the newest request renders");
        };
        assert_eq!(latest.generation, 3);
        assert!(renderer.mailbox.lock().latest.is_none());
    }

    #[test]
    fn a_failed_tick_is_reported_and_the_next_one_still_renders() {
        let (submitted, log) = mpsc::channel();
        let (delivered, mut frames) = futures::channel::mpsc::unbounded();
        let renderer = Renderer::start(
            move || {
                Ok(Box::new(Recording {
                    submitted,
                    done: Vec::new(),
                }))
            },
            move |frame| delivered.unbounded_send(frame).is_ok(),
        );
        renderer.post(request(FAILS));
        let wait = Duration::from_secs(5);
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Fast, FAILS));
        let failed = futures::executor::block_on(frames.next());
        assert!(matches!(failed, Some(Delivered::Failed(_))));
        renderer.post(request(2));
        assert_eq!(log.recv_timeout(wait).unwrap(), (Phase::Fast, 2));
    }

    #[test]
    fn a_tick_posted_as_the_refine_starts_cancels_it() {
        let mailbox = Mailbox::default();
        let Next::Refine(cancel) = next(&mailbox, Some(Instant::now()), false, false) else {
            panic!("a due refine runs");
        };
        let renderer = Renderer {
            mailbox: Arc::new(mailbox),
        };
        renderer.post(request(2));
        assert!(cancel.is_cancelled());
    }
}
