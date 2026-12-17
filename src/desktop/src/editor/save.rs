//! Develop edits reach the photo's XMP sidecar through one `SidecarStore` on its own
//! thread, so saves land in order, never stall a frame, and an outside change to the
//! sidecar is merged rather than overwritten. Saves queued behind one in progress
//! collapse to the newest document.
use std::{
    path::PathBuf,
    sync::{mpsc, Arc, Condvar, Mutex, PoisonError},
    time::{Duration, Instant},
};

use maple_sidecar::{Merged, SidecarDocument, SidecarStore};

use super::{Editor, SAVE_LIMIT};

pub struct Saved {
    pub sidecar: PathBuf,
    /// The edit generation the saved document carried.
    pub generation: u64,
    pub result: Result<Option<Merged>, String>,
}

type Queued = Arc<(Mutex<usize>, Condvar)>;

/// How the newest save the thread finished went: whether it left develop edits in the
/// sidecar, or why it failed.
pub type Outcome = Result<bool, String>;

type Last = Arc<Mutex<Option<(PathBuf, Outcome)>>>;

pub struct Saver {
    jobs: mpsc::Sender<(u64, SidecarDocument)>,
    queued: Queued,
    last: Last,
}

impl Saver {
    pub fn start(mut store: SidecarStore, done: impl Fn(Saved) + Send + 'static) -> Self {
        let (jobs, inbox) = mpsc::channel::<(u64, SidecarDocument)>();
        let queued: Queued = Arc::default();
        let counter = queued.clone();
        let last = Last::default();
        let finishing = last.clone();
        let _ = std::thread::Builder::new()
            .name("maple-editor-save".into())
            .spawn(move || {
                while let Ok(first) = inbox.recv() {
                    let (skipped, (generation, document)) = inbox
                        .try_iter()
                        .fold((0, first), |(skipped, _), newer| (skipped + 1, newer));
                    let result = store.save(&document).map_err(|error| error.to_string());
                    let outcome = result.as_ref().map(|merged| {
                        merged
                            .as_ref()
                            .map_or(&document, |merged| &merged.document)
                            .model
                            .has_render_adjustments()
                    });
                    *finishing.lock().unwrap_or_else(PoisonError::into_inner) =
                        Some((store.path().to_path_buf(), outcome.map_err(Clone::clone)));
                    let (count, idle) = &*counter;
                    let mut count = count.lock().unwrap_or_else(PoisonError::into_inner);
                    *count = count.saturating_sub(1 + skipped);
                    idle.notify_all();
                    drop(count);
                    done(Saved {
                        sidecar: store.path().to_path_buf(),
                        generation,
                        result,
                    });
                }
            });
        Self { jobs, queued, last }
    }

    pub fn save(&self, generation: u64, document: SidecarDocument) {
        let (count, _) = &*self.queued;
        *count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        if self.jobs.send((generation, document)).is_err() {
            *count.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        }
    }

    /// The sidecar the newest finished save was for, and how it went, for a caller that
    /// stops listening for `Saved` before it arrives.
    pub fn last(&self) -> Option<(PathBuf, Outcome)> {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Waits up to `limit` for queued saves to reach disk; false if some are still queued.
    pub fn drain(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let (count, idle) = &*self.queued;
        let mut count = count.lock().unwrap_or_else(PoisonError::into_inner);
        while *count > 0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            count = idle
                .wait_timeout(count, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }
}

impl Editor {
    pub fn save(&mut self) {
        if let Some(session) = self.session_mut() {
            session.history.commit(&session.document);
        }
        let generation = self.generation;
        if generation == self.saved_generation {
            return;
        }
        if let Some(session) = self.session() {
            session.saver.save(generation, session.document.clone());
            self.saved_generation = generation;
        }
    }

    /// Takes a finished save: an outside change merged into it is shown, with any
    /// edit made since kept on top.
    pub fn adopt_saved(&mut self, saved: Saved) -> Result<(), String> {
        let caught_up = saved.generation == self.generation;
        if caught_up && saved.result.is_ok() {
            self.close_failed = false;
            self.error = self
                .error
                .take()
                .filter(|error| !error.starts_with("Couldn't save"));
        }
        if saved.result.is_err() && self.saved_generation == saved.generation {
            self.saved_generation = 0;
        }
        let session = self.session_mut().ok_or("The editor closed")?;
        let Some(merged) = saved.result? else {
            return Ok(());
        };
        session.document = if caught_up {
            // Only a merge with no save behind it moves the steps: one adopted mid-drag
            // can be followed by a spurious merge of this editor's own queued save, which
            // would fold a step into its neighbour. The Linux app waits the same way.
            session.history.rebase(&merged);
            session.history.adopt(&merged.document);
            merged.document
        } else {
            merged
                .rebase(&session.document)
                .map_err(|error| error.to_string())?
        };
        self.generation += 1;
        if caught_up {
            self.saved_generation = self.generation;
        }
        self.request();
        Ok(())
    }

    /// Saves the last edit and waits for it. A failed save keeps the edit: the editor
    /// stays usable, shows why, and saves again on the next close.
    pub fn close(&mut self) -> Closing {
        self.save();
        let Some(session) = self.session() else {
            return Closing::Done(None);
        };
        if !session.saver.drain(SAVE_LIMIT) {
            return Closing::Queued;
        }
        match session.saver.last() {
            Some((_, Err(error))) => {
                self.saved_generation = 0;
                self.close_failed = true;
                self.error = Some(format!("Couldn't save: {error}").into());
                Closing::Failed(error)
            }
            last => {
                self.close_failed = false;
                Closing::Done(last.and_then(|(sidecar, outcome)| Some((sidecar, outcome.ok()?))))
            }
        }
    }
}

/// How leaving the editor went.
#[derive(Debug, PartialEq)]
pub enum Closing {
    /// Every save reached the sidecar: the newest one's path and whether it holds edits.
    Done(Option<(std::path::PathBuf, bool)>),
    /// A save was still running at the limit; it finishes on its own thread.
    Queued,
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn saves_land_in_the_sidecar_and_drain_waits_for_them() {
        let folder = tempfile::tempdir().unwrap();
        let photo = folder.path().join("a.dng");
        let (store, mut document) = SidecarStore::open(&photo).unwrap();
        let (done, saved) = channel();
        let saver = Saver::start(store, move |saved| {
            let _ = done.send(saved);
        });
        for (generation, exposure) in [(1, 0.5), (2, 1.25)] {
            document.model.exposure = exposure;
            saver.save(generation, document.clone());
        }
        assert!(saver.drain(Duration::from_secs(10)));
        let last = saved.iter().find(|saved| saved.generation == 2).unwrap();
        assert!(last.result.is_ok());
        let (_, reread) = SidecarStore::open(&photo).unwrap();
        assert_eq!(reread.model.exposure, 1.25);
        assert_eq!(saver.last().map(|(_, outcome)| outcome), Some(Ok(true)));

        document.model.exposure = 0.0;
        saver.save(3, document);
        assert!(saver.drain(Duration::from_secs(10)));
        let (sidecar, outcome) = saver.last().unwrap();
        assert_eq!(
            outcome,
            Ok(false),
            "the newest save, back at defaults, counts"
        );
        assert_eq!(sidecar, folder.path().join("a.xmp"));
    }

    #[test]
    fn a_failed_save_is_the_last_outcome_until_one_lands() {
        let folder = tempfile::tempdir().unwrap();
        let photo = folder.path().join("a.dng");
        let (store, mut document) = SidecarStore::open(&photo).unwrap();
        let saver = Saver::start(store, |_| {});
        let blocker = folder.path().join("a.xmp");
        std::fs::create_dir(&blocker).unwrap();
        document.model.exposure = 1.0;
        saver.save(1, document.clone());
        assert!(saver.drain(Duration::from_secs(10)));
        assert!(matches!(saver.last(), Some((_, Err(_)))));

        std::fs::remove_dir(&blocker).unwrap();
        saver.save(2, document);
        assert!(saver.drain(Duration::from_secs(10)));
        assert_eq!(saver.last().map(|(_, outcome)| outcome), Some(Ok(true)));
    }
}
