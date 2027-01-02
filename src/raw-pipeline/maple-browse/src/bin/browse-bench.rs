//! Headless grid-loading benchmark for the CI A/B perf gate (#6468).
//!
//! Prints one JSON object of `{"metric": milliseconds}`. `tools/perf_ab.py`
//! runs the base and head builds of this binary alternately on one runner and
//! compares medians, so absolute runner speed cancels out.

use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

use maple_browse::budget::DecodedBudget;
use maple_browse::budget::ViewId;
use maple_browse::wanted::WantedQueue;

const LISTING_ITEMS: usize = 100_000;
const SCREEN_TILES: usize = 60;
const SCROLL_FRAMES: usize = 2_000;

fn main() {
    let metrics = BTreeMap::from([
        ("wanted_scroll_100k_ms", time(scroll_wanted_queue)),
        ("budget_scroll_100k_ms", time(scroll_budget)),
    ]);
    let fields: Vec<String> = metrics
        .iter()
        .map(|(name, ms)| format!("\"{name}\": {ms:.3}"))
        .collect();
    println!("{{{}}}", fields.join(", "));
}

fn screen_at(frame: usize) -> std::ops::Range<usize> {
    let top = frame * LISTING_ITEMS / SCROLL_FRAMES;
    top.saturating_sub(SCREEN_TILES)..(top + 2 * SCREEN_TILES).min(LISTING_ITEMS)
}

fn scroll_wanted_queue() {
    let mut queue: WantedQueue<usize> = WantedQueue::new();
    for frame in 0..SCROLL_FRAMES {
        queue.set_wanted(screen_at(frame));
        for _ in 0..8 {
            black_box(queue.start_next());
        }
        if frame % 64 == 0 {
            queue.forget_unwanted();
        }
    }
}

fn scroll_budget() {
    let mut budget: DecodedBudget<usize, ()> = DecodedBudget::new(64 * 1024 * 1024);
    for frame in 0..SCROLL_FRAMES {
        let screen = screen_at(frame);
        budget.set_pins(ViewId(1), screen.clone());
        for key in screen.step_by(8) {
            if budget.get(&key).is_none() {
                black_box(budget.insert(key, (), 512 * 512 * 4));
            }
        }
    }
}

fn time(work: impl FnOnce()) -> f64 {
    let start = Instant::now();
    work();
    start.elapsed().as_secs_f64() * 1_000.0
}
