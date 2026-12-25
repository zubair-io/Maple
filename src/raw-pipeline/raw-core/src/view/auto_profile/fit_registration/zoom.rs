//! Centred zoom between the RAW render and the embedded preview.
//!
//! Some cameras save a preview of only the middle of the frame and record it
//! nowhere: DJI's telephoto modules cover 97% and 90% of the RAW's width. The
//! registration cannot start that far out and needs 95% shared coverage, so
//! the zoom is measured first and the fit then runs on the shared view.
use super::{features::Gray, optimizer, Warp};

/// The narrowest preview searched for, as a share of the RAW's width.
const NARROWEST: f64 = 0.8;
/// Above this share the common view keeps 95% of the frame, which the
/// registration carries by itself.
const WIDEST: f64 = 0.974;
const COARSE_EDGE: usize = 64;
const FINE_EDGE: usize = 128;
const COARSE_STEP: f64 = 0.01;
const FINE_STEP: f64 = 0.001;
/// Alignment a zoom must reach, as in [`super::register`].
const MINIMUM_CORRELATION: f64 = 0.6;
/// Share of the uncropped frame's misalignment a zoom may leave.
const MAXIMUM_MISFIT: f64 = 0.6;

fn centred(scale: f64) -> Warp {
    let offset = (1. - scale) * 0.5;
    Warp {
        coefficients: [scale, 0., offset, 0., scale, offset],
        ..Warp::IDENTITY
    }
}

fn best(source: &Gray, target: &Gray, low: f64, high: f64, step: f64) -> Option<(f64, f64)> {
    let steps = ((high - low) / step).round() as usize;
    (0..=steps)
        .map(|i| low + i as f64 * step)
        .filter_map(|s| optimizer::correlation(source, target, centred(s)).map(|c| (s, c)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The share of the RAW's width and height the preview covers, when it is a
/// centred crop the registration cannot carry.
pub(super) fn estimate(source: &Gray, target: &Gray) -> Option<f64> {
    if source.width.min(source.height) < COARSE_EDGE {
        return None;
    }
    let (src, dst) = (
        source.normalized(COARSE_EDGE),
        target.normalized(COARSE_EDGE),
    );
    let (coarse, _) = best(&src, &dst, NARROWEST, 1., COARSE_STEP)?;
    if coarse > WIDEST + COARSE_STEP {
        return None;
    }
    let (src, dst) = (source.normalized(FINE_EDGE), target.normalized(FINE_EDGE));
    let (scale, correlation) = best(
        &src,
        &dst,
        coarse - 2. * COARSE_STEP,
        coarse + 2. * COARSE_STEP,
        FINE_STEP,
    )?;
    let unzoomed = optimizer::correlation(&src, &dst, Warp::IDENTITY)?;
    (scale <= WIDEST
        && correlation >= MINIMUM_CORRELATION
        && 1. - correlation <= MAXIMUM_MISFIT * (1. - unzoomed))
        .then_some(scale)
}
