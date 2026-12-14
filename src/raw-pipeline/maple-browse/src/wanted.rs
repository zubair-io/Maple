//! The wanted-set queue behind visible-first loading.
//!
//! A view reports, every time what it shows changes, the keys it wants in
//! order: what is on screen first, then a page ahead, then a page behind.
//! [`WantedQueue::start_next`] hands out the best-ranked key that has not started.
//! A key that drops out of the list before it starts is simply never handed
//! out, so scrolling past a thousand tiles costs nothing for the tiles passed.
//! A key that has started stays started (in flight, or delivered and not yet
//! [`forget`](WantedQueue::forget)-ten), so a view reporting it again does not
//! load it twice.

use std::collections::HashMap;
use std::collections::HashSet;
use std::hash::Hash;

/// Keys a view wants, in priority order, minus the ones already started.
#[derive(Debug, Clone)]
pub struct WantedQueue<K> {
    wanted: Vec<K>,
    rank: HashMap<K, usize>,
    started: HashSet<K>,
    cursor: usize,
}

impl<K> Default for WantedQueue<K> {
    fn default() -> Self {
        Self {
            wanted: Vec::new(),
            rank: HashMap::new(),
            started: HashSet::new(),
            cursor: 0,
        }
    }
}

impl<K: Clone + Eq + Hash> WantedQueue<K> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the wanted list. `keys` is in priority order; a repeated key
    /// keeps its first (best) rank. Returns how many keys that were wanted
    /// and not started are no longer wanted, i.e. work dropped before it ran.
    pub fn set_wanted(&mut self, keys: impl IntoIterator<Item = K>) -> usize {
        let mut wanted: Vec<K> = Vec::new();
        let mut rank: HashMap<K, usize> = HashMap::new();
        for key in keys {
            if !rank.contains_key(&key) {
                rank.insert(key.clone(), wanted.len());
                wanted.push(key);
            }
        }
        let dropped = self
            .pending()
            .filter(|key| !rank.contains_key(*key))
            .count();
        self.wanted = wanted;
        self.rank = rank;
        self.cursor = 0;
        dropped
    }

    /// The best-ranked wanted key that has not started, now marked started.
    pub fn start_next(&mut self) -> Option<K> {
        while let Some(key) = self.wanted.get(self.cursor) {
            self.cursor += 1;
            if self.started.insert(key.clone()) {
                return Some(key.clone());
            }
        }
        None
    }

    /// Wanted keys that have not started, best first.
    pub fn pending(&self) -> impl Iterator<Item = &K> {
        self.wanted[self.cursor.min(self.wanted.len())..]
            .iter()
            .filter(|key| !self.started.contains(*key))
    }

    #[must_use]
    pub fn has_pending(&self) -> bool {
        self.pending().next().is_some()
    }

    /// Lets `key` be handed out again: its result was invalidated (the file
    /// changed) or evicted from the decoded cache. If it is still wanted and
    /// its rank is behind the cursor, the cursor moves back to it.
    pub fn forget(&mut self, key: &K) {
        if !self.started.remove(key) {
            return;
        }
        if let Some(&rank) = self.rank.get(key) {
            self.cursor = self.cursor.min(rank);
        }
    }

    /// Position of `key` in the current wanted list; 0 is the most wanted.
    #[must_use]
    pub fn rank(&self, key: &K) -> Option<usize> {
        self.rank.get(key).copied()
    }

    #[must_use]
    pub fn is_wanted(&self, key: &K) -> bool {
        self.rank.contains_key(key)
    }

    #[must_use]
    pub fn is_started(&self, key: &K) -> bool {
        self.started.contains(key)
    }

    /// Forgets every started key that is no longer wanted, so started-set
    /// bookkeeping stays proportional to what the view is near. Returns them.
    pub fn forget_unwanted(&mut self) -> Vec<K> {
        let unwanted: Vec<K> = self
            .started
            .iter()
            .filter(|key| !self.rank.contains_key(*key))
            .cloned()
            .collect();
        for key in &unwanted {
            self.started.remove(key);
        }
        unwanted
    }
}
