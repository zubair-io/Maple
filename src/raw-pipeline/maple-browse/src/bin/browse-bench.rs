//! Headless grid-loading benchmark for the CI A/B perf gate (#6468).
//!
//! Prints one JSON object of `{"metric": milliseconds}`. `tools/perf_ab.py`
//! runs the base and head builds of this binary alternately on one runner and
//! compares medians, so absolute runner speed cancels out.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use maple_browse::budget::DecodedBudget;
use maple_browse::budget::ViewId;
use maple_browse::thumb_pack::PackLimits;
use maple_browse::thumb_pack::ThumbKey;
use maple_browse::thumb_pack::ThumbPack;
use maple_browse::wanted::WantedQueue;

const FOLDER_PHOTOS: usize = 2_000;
const THUMB_BYTES: usize = 40 * 1024;
const LISTING_ITEMS: usize = 100_000;
const SCREEN_TILES: usize = 60;
const SCROLL_FRAMES: usize = 2_000;

fn main() {
    let scratch = env::temp_dir().join(format!("maple-browse-bench-{}", std::process::id()));
    let metrics = run(&scratch);
    let _ = fs::remove_dir_all(&scratch);
    let fields: Vec<String> = metrics
        .iter()
        .map(|(name, ms)| format!("\"{name}\": {ms:.3}"))
        .collect();
    println!("{{{}}}", fields.join(", "));
}

fn run(scratch: &Path) -> BTreeMap<&'static str, f64> {
    let keys: Vec<String> = (0..FOLDER_PHOTOS)
        .map(|index| {
            ThumbKey {
                path: &format!("/Volumes/Photos/2026/IMG_{index:05}.DNG"),
                modified_ns: 1_700_000_000_000_000_000 + index as i128,
                size: 60_000_000 + index as u64,
                sidecar_modified_ns: None,
                variant: "grid-512",
            }
            .to_string()
        })
        .collect();
    let thumb: Vec<u8> = (0..THUMB_BYTES).map(|i| (i * 31 % 251) as u8).collect();
    let pack_dir = scratch.join("pack");

    let mut metrics: BTreeMap<&'static str, f64> = BTreeMap::new();
    metrics.insert(
        "pack_cold_fill_2k_ms",
        time(|| {
            let mut pack = ThumbPack::open(&pack_dir, PackLimits::default()).expect("open pack");
            for key in &keys {
                pack.put(key, &thumb).expect("put");
            }
            pack.save_index().expect("save index");
        }),
    );
    metrics.insert(
        "pack_warm_open_and_read_2k_ms",
        time(|| {
            let mut pack = ThumbPack::open(&pack_dir, PackLimits::default()).expect("reopen");
            for key in &keys {
                black_box(pack.get(key).expect("warm hit"));
            }
        }),
    );
    metrics.insert("wanted_scroll_100k_ms", time(scroll_wanted_queue));
    metrics.insert("budget_scroll_100k_ms", time(scroll_budget));
    metrics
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
