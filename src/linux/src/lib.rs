//! Native Linux Rust desktop shell. Incremental delivery is tracked by #4317;
//! resident GPU previews and release qualification remain.

pub use maple_sidecar::controls;
pub mod diagnose;
pub mod library;
pub use maple_sidecar as sidecar;

pub mod app;
pub mod jobs;

pub mod export;

pub mod white_balance;

pub mod auto_adjust;

pub mod gpu_preview;

pub mod gpu_texture;

pub mod film;

pub mod detail;

mod detail_worker;
mod imported_auto;
mod raster_detail;

mod whole_detail;
