//! Auto Profile — per-image tone curve fit from the embedded JPEG preview.
//!
//! Spec: docs/superpowers/specs/2026-05-26-auto-profile-and-auto-setting-design.md
//!
//! Submodules:
//! - [`curve`]: `ProfileCurve` data type + per-channel CDF curve helpers.
//! - [`preview`]: embedded-JPEG extraction + Adobe RGB detection.
//! - [`apply`]: apply path (evaluates the per-channel curve into a packed
//!   RGB buffer in place; the matrix + Oklab correction branches short-
//!   circuit when the curve carries identity/zero values, which the #550
//!   display-space fit always produces — AgX owns chroma + cross-channel
//!   coupling now).
//! - [`fit_display`]: fit path (#550) — builds CDF curves from source/JPEG
//!   distributions in f32 sRGB-encoded display space (post-AgX), returns a
//!   per-channel-only [`curve::ProfileCurve`]. AgX runs unconditionally and
//!   the curve layers on top as a tone residual (vs the retired scene-linear
//!   fit that replaced AgX and carried a matrix + Oklab corrections).
//! - [`cache`]: bounded LRU keyed on `(raw_identity, mtime)` / bytes-hash
//!   that short-circuits the fit on second-and-after slider ticks. Sound as a
//!   RAW-identity key because every fit samples the PINNED develop (#1085) —
//!   see `pipeline::render::auto_fit_model::fit_develop_model_for`.
//! - [`camera_look`]: the measured tail for bodies whose RAWs carry no
//!   preview to fit.
//! - `preview_framing`: crops the fit buffer to the view a zoomed-in preview
//!   shows, so the fits pair the same scene points.
//! - [`preview_presence`]: whether a source has a usable embedded preview,
//!   remembered per source so the will-Auto-fit check decodes it once (#6271).
//! - [`preview_vignetting`]: how much of a bundled lens vignetting gain the
//!   embedded preview carries (#5791) — the one fit-develop field measured
//!   per RAW rather than pinned to the default.

pub mod apply;
pub mod apply_pipeline;
pub mod bake;
pub mod cache;
pub mod camera_look;
pub mod curve;
pub mod fit_display;
mod fit_registration;
pub mod lut;
mod lut_fit;
mod outcome;
mod paired_fit;
mod paired_observations;
pub mod pairs;
pub mod preview;
pub mod preview_coverage;
mod preview_framing;
pub mod preview_presence;
mod preview_raf_color;
mod preview_sources;
pub mod preview_vignetting;
mod solve;
mod toe;

pub use apply::{apply_curve, compress_input};
pub use apply_pipeline::apply_auto_profile;
pub use bake::{bake_auto_profile_lut, bake_profile_lut, DEFAULT_LUT_SIZE, MAX_LUT_SIZE};
pub use curve::{
    eval_channel, fit_channel_curve, ChannelCurve, ProfileCurve, IDENTITY_MATRIX,
    PROFILE_CURVE_FLAT_LEN,
};
pub use fit_display::{fit_curve_from_bytes_display, fit_curve_from_raw_display};
pub use outcome::AutoFitOutcome;
pub use preview::JpegColorSpace;
pub use preview_sources::PreviewSource;

#[cfg(test)]
mod tests;
