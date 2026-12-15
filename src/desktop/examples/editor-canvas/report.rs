//! The spike's JSON row: per-tick stage times and their percentiles, GPU and CPU fallback.
use std::{path::Path, time::Duration};

use serde::Serialize;

use crate::canvas::TickTimes;

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Tick {
    #[serde(flatten)]
    pub times: TickTimes,
    pub render_image_ms: f64,
    /// Slider move to the window drawing the new frame (GPU), or the whole develop (CPU).
    pub present_ms: f64,
}

impl Tick {
    pub fn gpu(times: TickTimes, render_image: Duration) -> Self {
        Self {
            times,
            render_image_ms: render_image.as_secs_f64() * 1000.0,
            present_ms: 0.0,
        }
    }

    pub fn cpu(times: TickTimes, total: Duration) -> Self {
        Self {
            times,
            render_image_ms: 0.0,
            present_ms: total.as_secs_f64() * 1000.0,
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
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
    pub dims: (u32, u32),
    pub open_ms: f64,
    /// "copy-back" or "zero-copy".
    pub mode: &'static str,
    /// Why `--zero-copy` ran the copy-back path instead.
    pub fallback: Option<String>,
    pub error: Option<String>,
    #[serde(skip)]
    pub gpu: Vec<Tick>,
    #[serde(skip)]
    pub cpu: Vec<Tick>,
}

#[derive(Serialize)]
struct Written<'a> {
    #[serde(flatten)]
    report: &'a Report,
    gpu_ticks: usize,
    gpu_summary: [(&'static str, Summary); 6],
    cpu_ticks: usize,
    cpu_summary: [(&'static str, Summary); 2],
    gpu: &'a [Tick],
    cpu: &'a [Tick],
}

impl Report {
    pub fn new(raw: &Path, long_edge: u32) -> Self {
        Self {
            raw: raw.display().to_string(),
            long_edge,
            mode: "copy-back",
            ..Self::default()
        }
    }

    pub fn opened(&mut self, adapter: String, open_ms: f64, dims: (u32, u32)) {
        self.adapter = adapter;
        self.open_ms = open_ms;
        self.dims = dims;
    }

    pub fn write(&self, out: &Path) -> Result<(), String> {
        let gpu = |pick: fn(&Tick) -> f64| summary(self.gpu.iter().map(pick));
        let cpu = |pick: fn(&Tick) -> f64| summary(self.cpu.iter().map(pick));
        let written = Written {
            report: self,
            gpu_ticks: self.gpu.len(),
            gpu_summary: [
                ("chain_submit_ms", gpu(|t| t.times.chain_submit_ms)),
                ("gpu_done_ms", gpu(|t| t.times.gpu_done_ms)),
                ("readback_ms", gpu(|t| t.times.readback_ms)),
                ("bgra_ms", gpu(|t| t.times.bgra_ms)),
                ("render_image_ms", gpu(|t| t.render_image_ms)),
                ("present_ms", gpu(|t| t.present_ms)),
            ],
            cpu_ticks: self.cpu.len(),
            cpu_summary: [
                ("develop_ms", cpu(|t| t.times.chain_submit_ms)),
                ("total_ms", cpu(|t| t.present_ms)),
            ],
            gpu: &self.gpu,
            cpu: &self.cpu,
        };
        let json = serde_json::to_string_pretty(&written).map_err(|error| error.to_string())?;
        std::fs::write(out, json).map_err(|error| error.to_string())
    }
}
