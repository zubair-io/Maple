//! Stateless zoom rules: the fit/fill detents, the zoom-step targets, the
//! named stops the badge cycles, and the focal-anchored pan derivations.

use super::geometry::{Point, Size};
use super::zoom::{
    DETENT_TOLERANCE, MAX_PIXEL_SCALE, MIN_EXPLICIT_ZOOM, MIN_FIT_FRACTION, ZOOM_STEP,
};

/// A pinch past the floor can shrink the image to `floor / (1 + FLOOR_STRETCH)`.
const FLOOR_STRETCH: f64 = 0.25;
/// UIScrollView's rubber-band coefficient.
const RUBBER_BAND: f64 = 0.55;
/// How deep into the band `unstretched` reads a frame at the stretch limit,
/// which the band only approaches.
const DEEPEST_STRETCH: f64 = 0.99;
const ACTUAL_SIZE: f64 = 1.0;

/// A named zoom level a user reaches deliberately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomStop {
    /// The whole image inside the viewport (`pixel_scale` 0).
    Fit,
    /// The image covers the whole viewport (no letterbox).
    Fill,
    /// 100%: one image pixel per real screen pixel.
    ActualSize,
}

/// Up to three distinct stops in cycle order — a fixed-capacity list so the
/// per-gesture path never allocates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoomStops {
    stops: [ZoomStop; 3],
    len: usize,
}

impl ZoomStops {
    /// The first three of `stops`; any beyond that are dropped.
    #[must_use]
    pub fn from_slice(stops: &[ZoomStop]) -> Self {
        let kept = &stops[..stops.len().min(3)];
        let mut out = [ZoomStop::Fit; 3];
        out[..kept.len()].copy_from_slice(kept);
        Self {
            stops: out,
            len: kept.len(),
        }
    }

    #[must_use]
    pub fn as_slice(&self) -> &[ZoomStop] {
        &self.stops[..self.len]
    }

    #[must_use]
    pub fn contains(&self, stop: ZoomStop) -> bool {
        self.as_slice().contains(&stop)
    }
}

/// Outcome of a zoom-out step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoomOutResult {
    /// Return to fit mode (pixel scale 0, pans cleared).
    SnapToFit,
    Scale(f64),
}

/// `|scale / stop − 1|`, infinite for a non-positive stop.
fn relative_distance(scale: f64, stop: f64) -> f64 {
    if stop > 0.0 {
        (scale / stop - 1.0).abs()
    } else {
        f64::INFINITY
    }
}

/// The fit or fill stop `scale` sits within `DETENT_TOLERANCE` of — the nearer
/// one when both bands overlap, fit on a tie. `None` outside both bands.
#[must_use]
pub fn detent(scale: f64, fit: f64, fill: f64) -> Option<ZoomStop> {
    let fit_distance = relative_distance(scale, fit);
    let fill_distance = relative_distance(scale, fill);
    let (stop, distance) = if fit_distance <= fill_distance {
        (ZoomStop::Fit, fit_distance)
    } else {
        (ZoomStop::Fill, fill_distance)
    };
    (distance <= DETENT_TOLERANCE).then_some(stop)
}

/// The zoom-in cap for this geometry: `MAX_PIXEL_SCALE`, raised to fit or
/// fill when either already exceeds it (a tiny image or crop), so zooming in
/// never shrinks the image and both stops stay reachable. Always ≥ fit, so
/// always above the `fit × MIN_FIT_FRACTION` floor.
#[must_use]
pub fn max_zoom(fit: f64, fill: f64) -> f64 {
    MAX_PIXEL_SCALE.max(fit).max(fill)
}

/// Live pinch scale: `start × magnification` (magnification is cumulative
/// since the gesture began) capped at `max_zoom(fit, fill)` and rubber-banded
/// below `fit × MIN_FIT_FRACTION` (`stretched_below`; the release springs
/// back to the floor). No detent applies while the fingers are down —
/// snapping onto fit or fill mid-gesture jumped the image — so the scale
/// follows the fingers continuously and the release settles it
/// (`pinch_ended`). A NaN product resolves to fit. A pinch that starts
/// outside that range (100% on an image that fits far above 100%) widens it
/// to the start, so pinching never moves the scale against the fingers; one
/// that starts stretched past the floor keeps it (`pinch_origin`).
#[must_use]
pub fn pinch_scale(start: f64, magnification: f64, fit: f64, fill: f64) -> f64 {
    let (floor, baseline) = pinch_origin(start, fit);
    let product = baseline * magnification;
    if product.is_nan() {
        return fit;
    }
    if product < floor {
        return stretched_below(floor, product);
    }
    product.min(max_zoom(fit, fill).max(start))
}

/// Pinched past the floor, the image keeps shrinking with growing resistance,
/// never below `floor / (1 + FLOOR_STRETCH)`: UIScrollView's rubber band,
/// `(1 − 1 / (x·c / d + 1))·d`, applied to the log of the scale so the give
/// feels the same at every size.
fn stretched_below(floor: f64, product: f64) -> f64 {
    let limit = (1.0 + FLOOR_STRETCH).ln();
    if product <= 0.0 {
        return floor / limit.exp();
    }
    let excess = (floor / product).ln();
    let give = (1.0 - 1.0 / (excess * RUBBER_BAND / limit + 1.0)) * limit;
    floor / give.exp()
}

/// The inverse of `stretched_below`: the scale the fingers asked for to show
/// `shown`. A frame at the stretch limit reads as the deepest stretch.
fn unstretched(floor: f64, shown: f64) -> f64 {
    let limit = (1.0 + FLOOR_STRETCH).ln();
    let depth = ((floor / shown).ln() / limit).min(DEEPEST_STRETCH);
    let excess = (1.0 / (1.0 - depth) - 1.0) * limit / RUBBER_BAND;
    floor / excess.exp()
}

/// True when `scale` lies in the rubber band below the floor: a stretch
/// caught mid-spring, by a pinch re-begun with another finger or a settle
/// the fingers interrupted (#6773). Actual size is a stop, never a stretch,
/// and so is anything further below the band.
#[must_use]
pub(super) fn is_stretched(scale: f64, fit: f64) -> bool {
    let floor = fit * MIN_FIT_FRACTION;
    scale < floor && scale >= floor / (1.0 + FLOOR_STRETCH) && scale != ACTUAL_SIZE
}

/// The floor of a pinch that started at `start`, and the scale its
/// magnification multiplies. A stretched start keeps the plain floor and
/// multiplies the unstretched scale, so magnification 1 reproduces it and
/// the release still springs back to the floor; any other start below the
/// floor widens the floor to itself.
fn pinch_origin(start: f64, fit: f64) -> (f64, f64) {
    let floor = fit * MIN_FIT_FRACTION;
    if is_stretched(start, fit) {
        (floor, unstretched(floor, start))
    } else {
        (floor.min(start), start)
    }
}

/// The floor and cap of a live pinch that started at `start`: the plain
/// range, widened to include a start outside it that is not a stretch.
#[must_use]
pub fn live_pinch_range(start: f64, fit: f64, fill: f64) -> (f64, f64) {
    (pinch_origin(start, fit).0, max_zoom(fit, fill).max(start))
}

/// A scale a pinch is re-captured at, held to the pinch's own range
/// `fit × MIN_FIT_FRACTION … max_zoom(fit, fill)`. Unlike `pinch_scale` the
/// range is not widened to the scale: a capture carried into new geometry
/// must come inside it. A NaN scale resolves to fit; the floor is applied
/// last.
#[must_use]
pub fn held_pinch_scale(scale: f64, fit: f64, fill: f64) -> f64 {
    if scale.is_nan() {
        return fit;
    }
    scale.min(max_zoom(fit, fill)).max(fit * MIN_FIT_FRACTION)
}

/// A frame a settle showed when it was interrupted, held to the zoom range
/// with the rubber band below the floor included, so a spring-back caught
/// mid-way stays where it is (`hold_shown`). A NaN scale resolves to fit.
#[must_use]
pub(super) fn held_shown_scale(scale: f64, fit: f64, fill: f64) -> f64 {
    if scale.is_nan() {
        return fit;
    }
    scale
        .min(max_zoom(fit, fill))
        .max(fit * MIN_FIT_FRACTION / (1.0 + FLOOR_STRETCH))
}

/// True when a discrete zoom `current → next` reaches fit's detent band from
/// the far side, so the step settles on fit instead of jumping over it.
/// Starting exactly at fit is never a crossing, and the band only captures a
/// step moving toward fit.
#[must_use]
pub fn crosses_fit(current: f64, next: f64, fit: f64) -> bool {
    if next < current {
        current > fit && next <= fit * (1.0 + DETENT_TOLERANCE)
    } else {
        current < fit && next >= fit * (1.0 - DETENT_TOLERANCE)
    }
}

/// A programmatic zoom target (toolbar "100%", ⌘1) clamped to
/// `MIN_EXPLICIT_ZOOM … MAX_PIXEL_SCALE`, so a programmatic 0 or NaN cannot
/// silently re-enter fit mode.
// `f64::clamp` would return NaN for a NaN scale; max/min resolves it to the floor.
#[allow(clippy::manual_clamp)]
#[must_use]
pub fn clamped_explicit_zoom(scale: f64) -> f64 {
    scale.max(MIN_EXPLICIT_ZOOM).min(MAX_PIXEL_SCALE)
}

/// The scale after one zoom-in step, capped at `cap` — but never below
/// `current`, so a step in can stall at the cap and never shrinks the image.
#[must_use]
pub fn zoom_in_target(current: f64, cap: f64) -> f64 {
    (current * ZOOM_STEP).min(cap).max(current)
}

/// One zoom-out step from `current`: a step from above fit that lands in (or
/// past) fit's band settles on fit; otherwise it divides by `ZOOM_STEP`, down
/// to `fit × MIN_FIT_FRACTION` — but never above `current`, so a step out from
/// below the floor (100% on an image that fits far above 100%) stays put.
#[must_use]
pub fn zoom_out_target(current: f64, fit: f64) -> ZoomOutResult {
    let next = current / ZOOM_STEP;
    if crosses_fit(current, next, fit) {
        ZoomOutResult::SnapToFit
    } else {
        ZoomOutResult::Scale(next.max(fit * MIN_FIT_FRACTION).min(current))
    }
}

/// The cycle `fit → fill → 100%`, dropping any stop within the detent band of
/// an earlier kept one (an image matching the viewport aspect has no separate
/// fill; a small image may fit at 100%). `actual_size` is the 100% stop's
/// scale, or `None` on a surface without one.
#[must_use]
pub fn distinct_stops(fit: f64, fill: f64, actual_size: Option<f64>) -> ZoomStops {
    let candidates = [
        Some((ZoomStop::Fit, fit)),
        Some((ZoomStop::Fill, fill)),
        actual_size.map(|scale| (ZoomStop::ActualSize, scale)),
    ];
    let mut stops = [ZoomStop::Fit; 3];
    let mut kept_scales = [0.0; 3];
    let mut len = 0;
    for (stop, scale) in candidates.into_iter().flatten() {
        let is_distinct = kept_scales[..len]
            .iter()
            .all(|&earlier| relative_distance(scale, earlier) > DETENT_TOLERANCE);
        if is_distinct {
            stops[len] = stop;
            kept_scales[len] = scale;
            len += 1;
        }
    }
    ZoomStops { stops, len }
}

/// The stop after `current` in `stops`, wrapping; a free scale (`None`) or a
/// stop not in the list returns to fit.
#[must_use]
pub fn next_stop(current: Option<ZoomStop>, stops: &[ZoomStop]) -> ZoomStop {
    current
        .and_then(|stop| stops.iter().position(|&candidate| candidate == stop))
        .map_or(ZoomStop::Fit, |index| stops[(index + 1) % stops.len()])
}

/// Pan that keeps the image point under `anchor` (viewport points) fixed
/// across `start_scale → new_scale`. With `C` the viewport centre:
/// `p₁ = (q − C) − ((q − C) − p₀)·(s₁/s₀)`; the display scale and the image
/// size cancel. A non-positive `start_scale` returns `start_pan`.
#[must_use]
pub fn anchored_pan(
    anchor: Point,
    viewport_points: Size,
    start_pan: Size,
    start_scale: f64,
    new_scale: f64,
) -> Size {
    live_pinch_pan(
        anchor,
        anchor,
        start_pan,
        start_scale,
        new_scale,
        viewport_points,
    )
}

/// Pan that keeps the image point under the gesture's START centroid under
/// the LIVE centroid across `start_scale → new_scale`:
/// `pan = a_live − (a_start − start_pan)·(new/start)`, `a = centroid − centre`.
/// Always derived from the start values, so per-frame clamping cannot drift
/// the anchor. A non-positive `start_scale` returns `start_pan`.
#[must_use]
pub fn live_pinch_pan(
    live_centroid: Point,
    start_centroid: Point,
    start_pan: Size,
    start_scale: f64,
    new_scale: f64,
    viewport_points: Size,
) -> Size {
    if start_scale.is_nan() || start_scale <= 0.0 {
        return start_pan;
    }
    let half_width = viewport_points.width / 2.0;
    let half_height = viewport_points.height / 2.0;
    let ratio = new_scale / start_scale;
    Size::new(
        (live_centroid.x - half_width)
            - ((start_centroid.x - half_width) - start_pan.width) * ratio,
        (live_centroid.y - half_height)
            - ((start_centroid.y - half_height) - start_pan.height) * ratio,
    )
}

#[cfg(test)]
#[path = "zoom_rules_tests.rs"]
mod tests;
