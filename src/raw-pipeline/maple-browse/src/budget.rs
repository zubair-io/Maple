//! Decoded images under a byte budget that never blanks the screen.
//!
//! Entries are evicted least recently used first, counted in bytes, not
//! entries: a 512 px tile and a 2,560 px preview are not the same cost. Each
//! view pins what it shows plus a page around it with [`DecodedBudget::set_pins`],
//! replacing its previous pins. A pinned entry is never evicted; when only
//! pinned entries are left the budget stays over its limit rather than drop a
//! tile that is on screen, and comes back under as pins move on.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::hash::Hash;

/// Identifies one view's pins (a grid, a filmstrip, a second window).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ViewId(pub u64);

#[derive(Debug, Clone)]
struct Entry<V> {
    value: V,
    bytes: usize,
    last_used: u64,
}

/// Byte-budgeted LRU of decoded values with per-view pins.
#[derive(Debug, Clone)]
pub struct DecodedBudget<K, V> {
    limit_bytes: usize,
    used_bytes: usize,
    tick: u64,
    entries: HashMap<K, Entry<V>>,
    by_age: BTreeMap<u64, K>,
    pins: HashMap<ViewId, HashSet<K>>,
    pin_counts: HashMap<K, usize>,
}

impl<K: Clone + Eq + Hash, V> DecodedBudget<K, V> {
    #[must_use]
    pub fn new(limit_bytes: usize) -> Self {
        Self {
            limit_bytes,
            used_bytes: 0,
            tick: 0,
            entries: HashMap::new(),
            by_age: BTreeMap::new(),
            pins: HashMap::new(),
            pin_counts: HashMap::new(),
        }
    }

    /// Stores `value` as the most recently used entry for `key`, replacing
    /// any previous value. Returns the keys evicted to make room, so a loader
    /// can forget them.
    pub fn insert(&mut self, key: K, value: V, bytes: usize) -> Vec<K> {
        self.remove(&key);
        let tick = self.next_tick();
        self.by_age.insert(tick, key.clone());
        self.entries.insert(
            key,
            Entry {
                value,
                bytes,
                last_used: tick,
            },
        );
        self.used_bytes += bytes;
        self.evict_to_limit()
    }

    /// The value for `key`, now the most recently used.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(key)?;
        self.by_age.remove(&entry.last_used);
        self.by_age.insert(tick, key.clone());
        entry.last_used = tick;
        Some(&entry.value)
    }

    /// The value for `key` without changing its age.
    #[must_use]
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|entry| &entry.value)
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        let entry = self.entries.remove(key)?;
        self.by_age.remove(&entry.last_used);
        self.used_bytes -= entry.bytes;
        Some(entry.value)
    }

    /// Replaces everything `view` pins. Returns keys evicted because they are
    /// no longer pinned and the budget is over its limit.
    pub fn set_pins(&mut self, view: ViewId, keys: impl IntoIterator<Item = K>) -> Vec<K> {
        let next: HashSet<K> = keys.into_iter().collect();
        let previous = self.pins.insert(view, next.clone()).unwrap_or_default();
        for key in previous.difference(&next) {
            self.unpin(key);
        }
        for key in next.difference(&previous) {
            *self.pin_counts.entry(key.clone()).or_insert(0) += 1;
        }
        self.evict_to_limit()
    }

    /// Drops every pin `view` holds (the view closed).
    pub fn drop_view(&mut self, view: ViewId) -> Vec<K> {
        for key in self.pins.remove(&view).unwrap_or_default() {
            self.unpin(&key);
        }
        self.evict_to_limit()
    }

    /// Evicts every unpinned entry (memory pressure). Returns their keys.
    pub fn trim_unpinned(&mut self) -> Vec<K> {
        self.evict_while(|_| true)
    }

    #[must_use]
    pub fn is_pinned(&self, key: &K) -> bool {
        self.pin_counts.contains_key(key)
    }

    #[must_use]
    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    #[must_use]
    pub fn limit_bytes(&self) -> usize {
        self.limit_bytes
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn unpin(&mut self, key: &K) {
        if let Some(count) = self.pin_counts.get_mut(key) {
            *count -= 1;
            if *count == 0 {
                self.pin_counts.remove(key);
            }
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    fn evict_to_limit(&mut self) -> Vec<K> {
        let limit = self.limit_bytes;
        self.evict_while(move |used| used > limit)
    }

    fn evict_while(&mut self, over: impl Fn(usize) -> bool) -> Vec<K> {
        let mut remaining = self.used_bytes;
        let mut victims: Vec<K> = Vec::new();
        for key in self.by_age.values() {
            if !over(remaining) {
                break;
            }
            if self.pin_counts.contains_key(key) {
                continue;
            }
            remaining -= self.entries.get(key).map_or(0, |entry| entry.bytes);
            victims.push(key.clone());
        }
        for key in &victims {
            self.remove(key);
        }
        victims
    }
}
