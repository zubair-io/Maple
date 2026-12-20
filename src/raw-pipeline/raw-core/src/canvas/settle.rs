//! The eased settle every canvas host draws (#6773): a zoom that lands
//! somewhere new is committed at once, and the picture then moves there from
//! what was on screen along a critically damped spring. Pure functions of
//! elapsed time, so a host that is interrupted can read exactly what it
//! shows. Hosts own only the clock and the drawing.

use super::geometry::Size;

/// How long a settle moves for; the spring is within half a point of rest by
/// then.
pub const SETTLE_SECONDS: f64 = 0.35;
/// Critically damped: `(1 + ωt)·e^(−ωt)` is about 0.1 % at `SETTLE_SECONDS`.
const SETTLE_OMEGA: f64 = 9.0 / SETTLE_SECONDS;

/// A critically damped spring from `from` toward `to`, `seconds` after it
/// starts at `velocity` units per second with natural frequency `omega`.
/// From rest it eases in and out; from a flick it carries on at that speed
/// and eases out. It never overshoots from rest.
#[must_use]
pub fn critically_damped(from: f64, to: f64, velocity: f64, omega: f64, seconds: f64) -> f64 {
    let away = from - to;
    to + (away + (velocity + omega * away) * seconds) * (-omega * seconds).exp()
}

/// A zoom as drawn: real pixels per image pixel, and the pan in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettleFrame {
    pub scale: f64,
    pub pan: Size,
}

impl SettleFrame {
    fn drawable(self) -> bool {
        self.scale.is_finite() && self.scale > 0.0 && self.pan.is_finite()
    }
}

/// True when `from` → `to` is worth animating: both can be drawn and they
/// differ by more than a hair.
#[must_use]
pub fn settle_moves(from: SettleFrame, to: SettleFrame) -> bool {
    let still = (from.scale / to.scale - 1.0).abs() < 1e-4
        && (from.pan.width - to.pan.width).abs() < 0.25
        && (from.pan.height - to.pan.height).abs() < 0.25;
    from.drawable() && to.drawable() && !still
}

/// The frame a settle from `from` to `to` shows `seconds` after it began, or
/// `None` once it has arrived. The scale eases geometrically, an even zoom
/// speed at every size; the pan linearly.
#[must_use]
pub fn settle_frame(from: SettleFrame, to: SettleFrame, seconds: f64) -> Option<SettleFrame> {
    if seconds.is_nan() || seconds >= SETTLE_SECONDS {
        return None;
    }
    let t = critically_damped(0.0, 1.0, 0.0, SETTLE_OMEGA, seconds.max(0.0));
    let lerp = |a: f64, b: f64| a + (b - a) * t;
    Some(SettleFrame {
        scale: from.scale * (to.scale / from.scale).powf(t),
        pan: Size::new(
            lerp(from.pan.width, to.pan.width),
            lerp(from.pan.height, to.pan.height),
        ),
    })
}

#[cfg(test)]
#[path = "settle_tests.rs"]
mod tests;
