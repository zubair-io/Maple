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

pub struct Saved {
    pub sidecar: PathBuf,
    /// The edit generation the saved document carried.
    pub generation: u64,
    pub result: Result<Option<Merged>, String>,
}

type Queued = Arc<(Mutex<usize>, Condvar)>;

pub struct Saver {
    jobs: mpsc::Sender<(u64, SidecarDocument)>,
    queued: Queued,
}

impl Saver {
    pub fn start(mut store: SidecarStore, done: impl Fn(Saved) + Send + 'static) -> Self {
        let (jobs, inbox) = mpsc::channel::<(u64, SidecarDocument)>();
        let queued: Queued = Arc::default();
        let counter = queued.clone();
        let _ = std::thread::Builder::new()
            .name("maple-editor-save".into())
            .spawn(move || {
                while let Ok(first) = inbox.recv() {
                    let (skipped, (generation, document)) = inbox
                        .try_iter()
                        .fold((0, first), |(skipped, _), newer| (skipped + 1, newer));
                    let result = store.save(&document).map_err(|error| error.to_string());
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
        Self { jobs, queued }
    }

    pub fn save(&self, generation: u64, document: SidecarDocument) {
        let (count, _) = &*self.queued;
        *count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        if self.jobs.send((generation, document)).is_err() {
            *count.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        }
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
    }
}
