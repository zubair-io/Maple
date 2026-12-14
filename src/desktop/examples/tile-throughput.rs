//! Times producing every grid tile of a folder on N threads, without a window: cold (empty thumbnail pack) then warm.
//!
//! Usage: tile-throughput <folder> [workers, default: available cores]
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::Instant,
};

use maple_browse::thumb_pack::{PackLimits, ThumbPack};
use maple_desktop::{hot_tier, library};

fn round(photos: &[library::Photo], workers: usize, pack: &Mutex<ThumbPack>) -> (f64, usize) {
    let next = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(photo) = photos.get(index) else {
                    return;
                };
                if hot_tier::thumbnail(photo, Some(pack)).is_err() {
                    failed.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    (
        started.elapsed().as_secs_f64() * 1000.0,
        failed.into_inner(),
    )
}

fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let folder = PathBuf::from(
        arguments
            .next()
            .ok_or("usage: tile-throughput <folder> [workers]")?,
    );
    let workers = arguments
        .next()
        .map(|value| value.parse::<usize>().map_err(|error| error.to_string()))
        .transpose()?
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |count| count.get()));
    let photos = library::scan(&folder).map_err(|error| error.to_string())?;
    let cache =
        std::env::temp_dir().join(format!("maple-desktop-throughput-{}", std::process::id()));
    std::fs::create_dir_all(&cache).map_err(|error| error.to_string())?;
    let pack = Mutex::new(
        ThumbPack::open(&cache, PackLimits::default()).map_err(|error| error.to_string())?,
    );
    for label in ["cold", "warm"] {
        let (millis, failed) = round(&photos, workers, &pack);
        println!(
            "{label}: {} tiles on {workers} threads in {millis:.0} ms ({:.2} ms/tile/thread, {failed} failed)",
            photos.len(),
            millis * workers as f64 / photos.len().max(1) as f64
        );
    }
    drop(pack);
    std::fs::remove_dir_all(&cache).map_err(|error| error.to_string())
}
