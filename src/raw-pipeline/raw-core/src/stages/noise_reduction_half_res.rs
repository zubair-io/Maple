//! Half-resolution chroma NR at native density (#6018): the full develop, its
//! deep-zoom tiles, and the scene-linear chains whenever they run at a
//! sampling scale of one. raw-gpu's `noise_reduction/half_grid.rs` is the
//! WGSL twin.
//!
//! Chroma NLM at native resolution was half of a default 24 MP export. Here
//! the Oklab a/b planes are box-averaged 2×2 on a grid anchored to the
//! developed frame, denoised with the search support the sized chain uses at
//! a 0.5 sampling scale (#3875), and bilinearly upsampled. The finest-scale
//! chroma residual (native minus its own upsampled 2×2 average) is almost all
//! noise; it is kept with weight `1 - t`, so the slider still runs
//! continuously from identity at 0 to fully half-resolution chroma at 100.
//! An isolated chroma spike (a hot pixel) is exactly that finest-scale
//! detail, while a one-pixel coloured line or edge is too. They differ in
//! their neighbours: a line pixel has at least two neighbours carrying detail
//! in the same direction, a speck has none. So a pixel's kept detail is
//! limited to the second-largest (and second-smallest) of its neighbours'
//! kept detail, widened to [`DESPECKLE_MARGIN`] either way; the
//! clamp ramps in up to the default amount so the slider stays continuous
//! at 0.
//!
//! The block grid and the fixed 0.25 / 0.75 upsampling weights depend only
//! on frame coordinates, so a tile or native window whose buffer starts at
//! `origin` reproduces the whole-frame result away from its edges;
//! [`HALF_RES_CHROMA_REACH_PX`] is that edge band.

use super::{chroma_params, oklab_planes, CHROMA_PATCH_RADIUS};
use crate::cancel::CancelToken;
use crate::color::oklab::oklab_to_rec2020;
use crate::image::{ColorSpace, Image};
use crate::stages::nlm::denoise_chroma_pair_cancellable;
use rayon::prelude::*;

/// `chroma_search_radius(0.5)`: the sized chain's support at half density.
const HALF_RES_SEARCH_RADIUS: usize = 2;

/// Native pixels per side a tile needs beyond its inner rect: the half-res
/// NLM stencil and one block of bilinear support, in native pixels, plus a
/// partial block at an odd buffer edge, plus the despeckle clamp's ring of
/// neighbour residuals.
pub const HALF_RES_CHROMA_REACH_PX: usize =
    2 * (CHROMA_PATCH_RADIUS + HALF_RES_SEARCH_RADIUS + 1) + 2 + 1;

/// The amount (the default `nr_color`) from which the despeckle clamp applies
/// in full; below it the clamp blends in linearly so amount 0 stays identity.
const DESPECKLE_FULL_AMOUNT: f32 = 25.0;

/// Oklab a/b detail a pixel keeps whatever its neighbours carry. Ordinary
/// texture stays below it and passes untouched, so only unsupported spikes
/// move; a tighter margin reshapes enough pixels to shift the Auto profile
/// fit (#1627 banding gate).
const DESPECKLE_MARGIN: f32 = 0.005;

/// Output rows per parallel band; each band computes one extra residual row
/// above and below for the clamp's neighbour ring.
const BAND_ROWS: usize = 32;

/// Block grid of a buffer whose first pixel sits at frame coordinate
/// `origin` along one axis.
#[derive(Clone, Copy)]
struct Axis {
    offset: usize,
    blocks: usize,
}

impl Axis {
    fn new(len: usize, origin: i32) -> Self {
        let offset = origin.rem_euclid(2) as usize;
        Self {
            offset,
            blocks: (len - 1 + offset) / 2 + 1,
        }
    }

    /// The buffer pixels block `b` covers.
    fn span(self, b: usize, len: usize) -> std::ops::Range<usize> {
        (2 * b).saturating_sub(self.offset)..(2 * b + 2 - self.offset).min(len)
    }

    fn block_of(self, i: usize) -> usize {
        (i + self.offset) / 2
    }

    /// The two blocks bilinear upsampling reads for pixel `i`, nearer first.
    fn taps(self, i: usize) -> (usize, usize) {
        let aligned = i + self.offset;
        let near = aligned / 2;
        let far = if aligned % 2 == 0 {
            near.saturating_sub(1)
        } else {
            (near + 1).min(self.blocks - 1)
        };
        (near, far)
    }
}

fn box_down(plane: &[f32], w: usize, h: usize, x: Axis, y: Axis) -> Vec<f32> {
    let mut means = vec![0.0f32; x.blocks * y.blocks];
    means
        .par_chunks_exact_mut(x.blocks)
        .enumerate()
        .for_each(|(by, row)| {
            let rows = y.span(by, h);
            for r in rows.clone() {
                for (c, v) in plane[r * w..(r + 1) * w].iter().enumerate() {
                    row[x.block_of(c)] += v;
                }
            }
            for (bx, m) in row.iter_mut().enumerate() {
                *m /= (x.span(bx, w).len() * rows.len()) as f32;
            }
        });
    means
}

fn sample(plane: &[f32], stride: usize, x: Axis, y: Axis, c: usize, r: usize) -> f32 {
    let ((xn, xf), (yn, yf)) = (x.taps(c), y.taps(r));
    let at = |bx: usize, by: usize| plane[by * stride + bx];
    0.75 * (0.75 * at(xn, yn) + 0.25 * at(xf, yn)) + 0.25 * (0.75 * at(xn, yf) + 0.25 * at(xf, yf))
}

/// `denoised + residual`, pulled `strength` of the way to `denoised` plus the
/// residual clamped into `support` widened to [`DESPECKLE_MARGIN`]. A
/// non-finite value, or a ring with no finite residual (a NaN or infinite
/// sensel nearby), is left alone for the endcap scrub, exactly as before the
/// clamp existed.
fn despeckle(denoised: f32, residual: f32, support: Option<(f32, f32)>, strength: f32) -> f32 {
    let value = denoised + residual;
    match support {
        Some((lo, hi)) if value.is_finite() => {
            let kept = residual.clamp(lo.min(-DESPECKLE_MARGIN), hi.max(DESPECKLE_MARGIN));
            value + strength * (denoised + kept - value)
        }
        _ => value,
    }
}

/// The second-smallest and second-largest finite residual among the
/// neighbours of pixel `(c, r)` of a `w × h` buffer, read from the three-row
/// window `lines` (rows `r - 1 ..= r + 1`, each `w` long), so detail that only
/// one neighbour shares stays clamped. Only neighbours inside the buffer
/// count: a replicated edge would count the pixel's own detail as support.
/// With a single finite neighbour, that neighbour bounds both sides.
fn neighbour_support(lines: &[f32], w: usize, h: usize, c: usize, r: usize) -> Option<(f32, f32)> {
    let cols = [c.saturating_sub(1), c, (c + 1).min(w - 1)];
    let inside = |k: usize| {
        let (dr, dc) = (k / 3, k % 3);
        k != 4
            && (dr != 0 || r > 0)
            && (dr != 2 || r + 1 < h)
            && (dc != 0 || c > 0)
            && (dc != 2 || c + 1 < w)
    };
    let (count, low, high) = (0..9)
        .filter(|&k| inside(k))
        .map(|k| lines[(k / 3) * w + cols[k % 3]])
        .filter(|v| v.is_finite())
        .fold(
            (0usize, [f32::INFINITY; 2], [f32::NEG_INFINITY; 2]),
            |(count, low, high), v| {
                let low = if v < low[0] {
                    [v, low[0]]
                } else if v < low[1] {
                    [low[0], v]
                } else {
                    low
                };
                let high = if v > high[0] {
                    [v, high[0]]
                } else if v > high[1] {
                    [high[0], v]
                } else {
                    high
                };
                (count + 1, low, high)
            },
        );
    match count {
        0 => None,
        1 => Some((low[0], high[0])),
        _ => Some((low[1], high[1])),
    }
}

/// `origin` is the buffer's top-left in the developed frame: `(0, 0)` for a
/// whole frame, the trimmed tile's or the native window's origin otherwise.
pub(super) fn apply_color_half_res_cancellable(
    img: &mut Image,
    amount: f32,
    cancel: CancelToken<'_>,
    noise_profile: Option<&[f32]>,
    iso: u32,
    origin: (i32, i32),
) {
    let strength = (amount / DESPECKLE_FULL_AMOUNT).clamp(0.0, 1.0);
    denoise(img, amount, cancel, noise_profile, iso, origin, strength);
}

/// The same filter with the despeckle clamp switched off: the reference the
/// GPU parity gates use to prove the clamp actually moved their input.
#[cfg(any(test, feature = "test-support"))]
pub(super) fn apply_color_half_res_without_despeckle(
    img: &mut Image,
    amount: f32,
    noise_profile: Option<&[f32]>,
    iso: u32,
) {
    denoise(
        img,
        amount,
        CancelToken::never(),
        noise_profile,
        iso,
        (0, 0),
        0.0,
    );
}

fn denoise(
    img: &mut Image,
    amount: f32,
    cancel: CancelToken<'_>,
    noise_profile: Option<&[f32]>,
    iso: u32,
    origin: (i32, i32),
    strength: f32,
) {
    img.assert_space(ColorSpace::SceneLinearRec2020);
    let (w, h) = (img.width as usize, img.height as usize);
    if amount.abs() < 1e-3 || w == 0 || h == 0 {
        return;
    }
    let params = super::NlmParams {
        search_radius: HALF_RES_SEARCH_RADIUS,
        ..chroma_params(amount)
    };
    let residual_weight = 1.0 - (amount / 100.0).clamp(0.0, 1.0);
    let (x, y) = (Axis::new(w, origin.0), Axis::new(h, origin.1));
    let (l_plane, a_plane, b_plane) = oklab_planes(&img.pixels);
    let (half_l, half_a, half_b) = (
        box_down(&l_plane, w, h, x, y),
        box_down(&a_plane, w, h, x, y),
        box_down(&b_plane, w, h, x, y),
    );
    let (den_a, den_b) = denoise_chroma_pair_cancellable(
        &half_a,
        &half_b,
        x.blocks,
        y.blocks,
        params,
        cancel,
        &half_l,
        noise_profile,
        iso,
    );
    let stride = x.blocks;
    img.pixels
        .par_chunks_mut(w * BAND_ROWS)
        .enumerate()
        .for_each(|(band, rows)| {
            let first = band * BAND_ROWS;
            let count = rows.len() / w;
            let residuals = |noisy: &[f32], native: &[f32]| -> Vec<f32> {
                (0..count + 2)
                    .flat_map(|k| {
                        let r = (first + k).saturating_sub(1).min(h - 1);
                        (0..w).map(move |c| {
                            residual_weight
                                * (native[r * w + c] - sample(noisy, stride, x, y, c, r))
                        })
                    })
                    .collect()
            };
            let (residuals_a, residuals_b) =
                (residuals(&half_a, &a_plane), residuals(&half_b, &b_plane));
            for (k, row) in rows.chunks_exact_mut(w).enumerate() {
                let r = first + k;
                for (c, dst) in row.iter_mut().enumerate() {
                    let up = |residuals: &[f32], den: &[f32]| {
                        let window = &residuals[k * w..(k + 3) * w];
                        despeckle(
                            sample(den, stride, x, y, c, r),
                            window[w + c],
                            neighbour_support(window, w, h, c, r),
                            strength,
                        )
                    };
                    *dst = oklab_to_rec2020([
                        l_plane[r * w + c],
                        up(&residuals_a, &den_a),
                        up(&residuals_b, &den_b),
                    ]);
                }
            }
        });
}

#[cfg(test)]
#[path = "noise_reduction_half_res_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "noise_reduction_half_res_orient_tests.rs"]
mod orient_tests;
