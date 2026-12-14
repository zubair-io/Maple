//! Worker threads that load what a view wants, best-ranked first.
//!
//! The view calls [`Loader::set_wanted`] whenever what it shows changes and
//! [`Loader::drain`] when it draws. Workers start on demand up to a cap and
//! exit after [`Loader::IDLE_EXIT`] with nothing to do, so an idle folder
//! holds no threads. Several workers mean one slow file (a sleeping network
//! drive) holds up one tile, not the grid.

use std::hash::Hash;
use std::mem;
use std::panic;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::thread;
use std::time::Duration;

use crate::wanted::WantedQueue;

/// One finished load. `value` is `None` when the job failed or panicked; the key stays
/// started, so it is not retried until [`Loader::forget`].
#[derive(Debug, Clone, PartialEq)]
pub struct Delivery<K, V> {
    pub key: K,
    pub value: Option<V>,
}

struct State<K, V> {
    queue: WantedQueue<K>,
    delivered: Vec<Delivery<K, V>>,
    workers: usize,
    idle_workers: usize,
    shut_down: bool,
}

struct Shared<K, V, J, N> {
    state: Mutex<State<K, V>>,
    work_ready: Condvar,
    job: J,
    notify: N,
    max_workers: usize,
    idle_exit: Duration,
}

/// Loads keys with `job` on up to `max_workers` threads, in wanted order.
pub struct Loader<K, V, J, N> {
    shared: Arc<Shared<K, V, J, N>>,
}

impl<K, V, J, N> Loader<K, V, J, N>
where
    K: Clone + Eq + Hash + Send + 'static,
    V: Send + 'static,
    J: Fn(&K) -> Option<V> + Send + Sync + 'static,
    N: Fn() + Send + Sync + 'static,
{
    pub const IDLE_EXIT: Duration = Duration::from_secs(30);

    /// `job` runs on a worker thread for each key. `notify` runs on that
    /// thread after each delivery; use it to wake the UI, never to draw.
    /// `max_workers` is clamped to at least 1.
    #[must_use]
    pub fn new(max_workers: usize, job: J, notify: N) -> Self {
        Self::with_idle_exit(max_workers, Self::IDLE_EXIT, job, notify)
    }

    #[must_use]
    pub fn with_idle_exit(max_workers: usize, idle_exit: Duration, job: J, notify: N) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    queue: WantedQueue::new(),
                    delivered: Vec::new(),
                    workers: 0,
                    idle_workers: 0,
                    shut_down: false,
                }),
                work_ready: Condvar::new(),
                job,
                notify,
                max_workers: max_workers.max(1),
                idle_exit,
            }),
        }
    }

    /// Replaces what the view wants, best first. Returns how many queued keys
    /// were dropped before they started.
    pub fn set_wanted(&self, keys: impl IntoIterator<Item = K>) -> usize {
        let mut state = lock(&self.shared.state);
        let dropped = state.queue.set_wanted(keys);
        self.wake_or_spawn(&mut state);
        dropped
    }

    /// Lets `key` load again if it is still wanted.
    pub fn forget(&self, key: &K) {
        let mut state = lock(&self.shared.state);
        state.queue.forget(key);
        self.wake_or_spawn(&mut state);
    }

    /// Everything delivered since the last call, in delivery order.
    pub fn drain(&self) -> Vec<Delivery<K, V>> {
        mem::take(&mut lock(&self.shared.state).delivered)
    }

    #[must_use]
    pub fn worker_count(&self) -> usize {
        lock(&self.shared.state).workers
    }

    fn wake_or_spawn(&self, state: &mut MutexGuard<'_, State<K, V>>) {
        let pending = state.queue.pending().take(self.shared.max_workers).count();
        if pending == 0 {
            return;
        }
        if state.idle_workers > 0 {
            self.shared.work_ready.notify_all();
        }
        let unserved = pending.saturating_sub(state.idle_workers);
        let room = self.shared.max_workers.saturating_sub(state.workers);
        for _ in 0..unserved.min(room) {
            let spawned = thread::Builder::new()
                .name("maple-browse-loader".into())
                .spawn({
                    let shared = Arc::clone(&self.shared);
                    move || worker(&shared)
                });
            if spawned.is_err() {
                break;
            }
            state.workers += 1;
        }
    }
}

impl<K, V, J, N> Drop for Loader<K, V, J, N> {
    fn drop(&mut self) {
        lock(&self.shared.state).shut_down = true;
        self.shared.work_ready.notify_all();
    }
}

fn worker<K, V, J, N>(shared: &Shared<K, V, J, N>)
where
    K: Clone + Eq + Hash,
    J: Fn(&K) -> Option<V>,
    N: Fn(),
{
    let mut state = lock(&shared.state);
    loop {
        if state.shut_down {
            break;
        }
        if let Some(key) = state.queue.start_next() {
            if state.queue.has_pending() && state.idle_workers > 0 {
                shared.work_ready.notify_one();
            }
            drop(state);
            let value =
                panic::catch_unwind(AssertUnwindSafe(|| (shared.job)(&key))).unwrap_or(None);
            state = lock(&shared.state);
            state.delivered.push(Delivery { key, value });
            drop(state);
            (shared.notify)();
            state = lock(&shared.state);
            continue;
        }
        state.idle_workers += 1;
        let (woken, timeout) = shared
            .work_ready
            .wait_timeout(state, shared.idle_exit)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state = woken;
        state.idle_workers -= 1;
        if timeout.timed_out() && !state.queue.has_pending() {
            break;
        }
    }
    state.workers -= 1;
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
