//! The benchmark's JSON row: per-frame stage times and their percentiles by phase,
//! and the CPU fallback's develop for comparison.
use std::{path::Path, time::Duration};

use maple_desktop::editor::canvas::{Frame, FrameTimes, Phase};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Tick {
    pub phase: Phase,
    pub width: u32,
    pub height: u32,
    /// Drawn from the GPU's texture, without a copy.
    pub surface: bool,
    #[serde(flatten)]
    pub times: FrameTimes,
    /// Posting the edit to its frame reaching the UI thread.
    pub received_ms: f64,
    /// Posting the edit to the window having drawn its frame (GPU), or the whole develop (CPU).
    pub present_ms: f64,
    /// The UI thread's first paint of the frame: GPUI's upload of a read-back image.
    /// `None` for a frame never painted (an empty canvas).
    pub paint_ms: Option<f64>,
}

impl Tick {
    pub fn of(frame: &Frame, received: Duration, present: Duration) -> Self {
        Self {
            phase: frame.phase,
            width: frame.size.0,
            height: frame.size.1,
            surface: frame.pixels.image().is_none(),
            times: frame.times,
            received_ms: received.as_secs_f64() * 1000.0,
            present_ms: present.as_secs_f64() * 1000.0,
            paint_ms: None,
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    pub count: usize,
    pub p50: f64,
    pub p95: f64,
    pub max: f64,
}

fn summary(values: impl Iterator<Item = f64>) -> Summary {
    let mut sorted: Vec<f64> = values.collect();
    if sorted.is_empty() {
        return Summary::default();
    }
    sorted.sort_by(f64::total_cmp);
    let at = |quantile: f64| sorted[((sorted.len() - 1) as f64 * quantile).round() as usize];
    Summary {
        count: sorted.len(),
        p50: at(0.5),
        p95: at(0.95),
        max: sorted[sorted.len() - 1],
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub raw: String,
    pub long_edge: u32,
    pub adapter: String,
    pub decode_ms: f64,
    pub error: Option<String>,
    #[serde(skip)]
    pub ticks: Vec<Tick>,
    #[serde(skip)]
    pub cpu: Vec<Tick>,
}

#[derive(Serialize)]
struct Written<'a> {
    #[serde(flatten)]
    report: &'a Report,
    fast: [(&'static str, Summary); 6],
    refine: [(&'static str, Summary); 6],
    cpu_develop_ms: Summary,
    ticks: &'a [Tick],
    cpu: &'a [Tick],
}

impl Report {
    pub fn new(raw: &Path, long_edge: u32) -> Self {
        Self {
            raw: raw.display().to_string(),
            long_edge,
            ..Self::default()
        }
    }

    fn phase(&self, phase: Phase) -> [(&'static str, Summary); 6] {
        let pick = |field: fn(&Tick) -> Option<f64>| {
            summary(
                self.ticks
                    .iter()
                    .filter(|tick| tick.phase == phase)
                    .filter_map(field),
            )
        };
        [
            ("submit_ms", pick(|t| Some(t.times.submit_ms))),
            ("ready_ms", pick(|t| Some(t.times.ready_ms))),
            ("unpad_ms", pick(|t| Some(t.times.unpad_ms))),
            ("received_ms", pick(|t| Some(t.received_ms))),
            ("paint_ms", pick(|t| t.paint_ms)),
            ("present_ms", pick(|t| Some(t.present_ms))),
        ]
    }

    pub fn write(&self, out: &Path) -> Result<(), String> {
        let written = Written {
            report: self,
            fast: self.phase(Phase::Fast),
            refine: self.phase(Phase::Refine),
            cpu_develop_ms: summary(self.cpu.iter().map(|tick| tick.present_ms)),
            ticks: &self.ticks,
            cpu: &self.cpu,
        };
        let json = serde_json::to_string_pretty(&written).map_err(|error| error.to_string())?;
        std::fs::write(out, json).map_err(|error| error.to_string())
    }
}
