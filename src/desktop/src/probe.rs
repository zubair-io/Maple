//! Launch, fill and scroll timings for the spike's `--bench` run, written as one JSON row.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use serde::Serialize;

/// 60 Hz; a frame later than 1.5 periods missed at least one vsync.
const FRAME_PERIOD_MS: f64 = 1000.0 / 60.0;
const SETTLE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    WaitingForFirstScreen,
    Scrolling,
    /// At the bottom: sample the last viewport until its tiles settle.
    Settling(Instant),
    Done,
}

pub struct Probe {
    pub out: PathBuf,
    pub speed_px_per_s: f32,
    launched: Instant,
    phase: Phase,
    first_frame: Option<Duration>,
    first_screen: Option<Duration>,
    scan: Option<Duration>,
    opened: Option<Instant>,
    last_frame: Option<Instant>,
    intervals_ms: Vec<f64>,
    view_ms: Vec<f64>,
    blank_frames: usize,
    blank_tiles: usize,
    failed_tiles: usize,
    tiles_drawn: usize,
}

#[derive(Serialize)]
pub struct Row {
    pub photos: usize,
    pub tiles_produced: usize,
    pub decoded_mb_held: f64,
    pub folder_scan_ms: f64,
    pub launch_to_first_frame_ms: f64,
    pub launch_to_first_screen_ms: f64,
    pub open_to_first_screen_ms: f64,
    pub scroll_speed_px_per_s: f32,
    pub scroll_frames: usize,
    pub frame_ms_median: f64,
    pub frame_ms_p95: f64,
    pub frame_ms_p99: f64,
    pub frame_ms_max: f64,
    pub view_build_ms_median: f64,
    pub view_build_ms_p99: f64,
    pub dropped_frames: usize,
    pub frames_with_blank_tiles: usize,
    pub blank_tile_share: f64,
    /// Tiles shown as "No preview": a run with any is not a successful fill.
    pub failed_tile_share: f64,
    pub peak_rss_mb: f64,
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn percentile(sorted: &[f64], share: f64) -> f64 {
    sorted
        .get(((sorted.len() as f64 - 1.0) * share).round() as usize)
        .copied()
        .unwrap_or(0.0)
}

/// Peak resident memory; Windows reports 0 until the shell needs it there.
#[cfg(unix)]
fn peak_rss_mb() -> f64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: getrusage fills the struct it is given and RUSAGE_SELF is always valid.
    let usage = unsafe {
        libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr());
        usage.assume_init()
    };
    let max_rss = usage.ru_maxrss as f64;
    if cfg!(target_os = "macos") {
        max_rss / f64::from(1 << 20)
    } else {
        max_rss / 1024.0
    }
}

#[cfg(not(unix))]
fn peak_rss_mb() -> f64 {
    0.0
}

impl Probe {
    pub fn new(launched: Instant, out: PathBuf, speed_px_per_s: f32) -> Self {
        Self {
            out,
            speed_px_per_s,
            launched,
            phase: Phase::WaitingForFirstScreen,
            first_frame: None,
            first_screen: None,
            scan: None,
            opened: None,
            last_frame: None,
            intervals_ms: Vec::new(),
            view_ms: Vec::new(),
            blank_frames: 0,
            blank_tiles: 0,
            failed_tiles: 0,
            tiles_drawn: 0,
        }
    }

    pub fn folder_opened(&mut self, scan: Duration) {
        self.scan = Some(scan);
        self.opened = Some(Instant::now());
    }

    pub fn is_scrolling(&self) -> bool {
        self.phase == Phase::Scrolling
    }

    pub fn is_done(&self) -> bool {
        self.phase == Phase::Done
    }

    /// Called once per drawn frame with how many visible tiles were still loading or failed; returns the scroll distance for this frame. An empty folder counts as a full first screen.
    pub fn frame(
        &mut self,
        visible: usize,
        blank: usize,
        failed: usize,
        empty_folder: bool,
    ) -> f32 {
        let now = Instant::now();
        self.first_frame.get_or_insert(now - self.launched);
        let waited_too_long = self
            .opened
            .is_some_and(|opened| now - opened > SETTLE_TIMEOUT);
        if self.phase == Phase::WaitingForFirstScreen
            && self.opened.is_some()
            && (visible > 0 || empty_folder)
            && (blank == 0 || waited_too_long)
        {
            self.first_screen = Some(now - self.launched);
            self.tiles_drawn += visible;
            self.blank_tiles += blank;
            self.failed_tiles += failed;
            self.phase = Phase::Scrolling;
            self.last_frame = Some(now);
            return 0.0;
        }
        if let Phase::Settling(since) = self.phase {
            if blank == 0 || now - since > SETTLE_TIMEOUT {
                self.tiles_drawn += visible;
                self.blank_tiles += blank;
                self.failed_tiles += failed;
                self.phase = Phase::Done;
            }
            return 0.0;
        }
        if self.phase != Phase::Scrolling {
            return 0.0;
        }
        let interval = self.last_frame.map_or(Duration::ZERO, |last| now - last);
        self.last_frame = Some(now);
        self.intervals_ms.push(millis(interval));
        self.tiles_drawn += visible;
        self.blank_tiles += blank;
        self.failed_tiles += failed;
        self.blank_frames += usize::from(blank > 0);
        self.speed_px_per_s * interval.as_secs_f32()
    }

    /// Time the browser spent building its element tree this frame (render plus the visible rows), excluding GPUI layout, paint and present.
    pub fn view_built(&mut self, took: Duration) {
        if self.phase == Phase::Scrolling {
            self.view_ms.push(millis(took));
        }
    }

    pub fn reached_end(&mut self) {
        self.phase = Phase::Settling(Instant::now());
    }

    pub fn row(&self, photos: usize, tiles_produced: usize, held_bytes: usize) -> Row {
        let mut sorted = self.intervals_ms.clone();
        sorted.sort_by(f64::total_cmp);
        let mut view = self.view_ms.clone();
        view.sort_by(f64::total_cmp);
        let first_screen = self.first_screen.unwrap_or_default();
        let opened_after = self
            .opened
            .map_or(Duration::ZERO, |opened| opened - self.launched);
        Row {
            photos,
            tiles_produced,
            decoded_mb_held: held_bytes as f64 / f64::from(1 << 20),
            folder_scan_ms: millis(self.scan.unwrap_or_default()),
            launch_to_first_frame_ms: millis(self.first_frame.unwrap_or_default()),
            launch_to_first_screen_ms: millis(first_screen),
            open_to_first_screen_ms: millis(first_screen.saturating_sub(opened_after)),
            scroll_speed_px_per_s: self.speed_px_per_s,
            scroll_frames: sorted.len(),
            frame_ms_median: percentile(&sorted, 0.5),
            frame_ms_p95: percentile(&sorted, 0.95),
            frame_ms_p99: percentile(&sorted, 0.99),
            frame_ms_max: sorted.last().copied().unwrap_or(0.0),
            view_build_ms_median: percentile(&view, 0.5),
            view_build_ms_p99: percentile(&view, 0.99),
            dropped_frames: sorted
                .iter()
                .filter(|interval| **interval > FRAME_PERIOD_MS * 1.5)
                .count(),
            frames_with_blank_tiles: self.blank_frames,
            blank_tile_share: self.blank_tiles as f64 / self.tiles_drawn.max(1) as f64,
            failed_tile_share: self.failed_tiles as f64 / self.tiles_drawn.max(1) as f64,
            peak_rss_mb: peak_rss_mb(),
        }
    }
}
