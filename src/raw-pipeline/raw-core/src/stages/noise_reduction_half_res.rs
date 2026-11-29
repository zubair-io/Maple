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
//! detail, so the add-back may not carry a pixel more than
//! [`DESPECKLE_MARGIN`] outside the range of the denoised chroma over its 3×3
//! neighbourhood, unless at least [`DESPECKLE_SUPPORT`] of its eight
//! neighbours land beyond that widened range on the same side: a one-pixel
//! colour line has two such neighbours along it, a lone speck has none. The
//! clamp ramps in up to the default amount so the slider stays continuous
//! at 0.
//!
//! The block grid and the fixed 0.25 / 0.75 upsampling weights depend only
//! on frame coordinates, so a tile or native window whose buffer starts at
//! `origin` reproduces the whole-frame result away from its edges;
//! [`HALF_RES_CHROMA_REACH_PX`] is that edge band. The grid is anchored to
//! the upright frame the live chains filter; a sensor-order buffer converts
//! its origin with [`upright_grid_origin`].

use super::{chroma_params, oklab_planes, CHROMA_PATCH_RADIUS};
use crate::cancel::CancelToken;
use crate::color::oklab::oklab_to_rec2020;
use crate::image::{ColorSpace, ExifOrientation, Image};
use crate::stages::nlm::denoise_chroma_pair_cancellable;
use rayon::prelude::*;

/// `chroma_search_radius(0.5)`: the sized chain's support at half density.
const HALF_RES_SEARCH_RADIUS: usize = 2;

/// Native pixels per side a tile needs beyond its inner rect: the half-res
/// NLM stencil and one block of bilinear support, in native pixels, plus a
/// partial block at an odd buffer edge, plus the despeckle clamp's 3×3 range
/// and the neighbours' add-back its support test reads one ring further out.
pub const HALF_RES_CHROMA_REACH_PX: usize =
    2 * (CHROMA_PATCH_RADIUS + HALF_RES_SEARCH_RADIUS + 1) + 2 + 2;

/// The amount (the default `nr_color`) from which the despeckle clamp applies
/// in full; below it the clamp blends in linearly so amount 0 stays identity.
const DESPECKLE_FULL_AMOUNT: f32 = 25.0;

/// Oklab a/b distance a pixel may sit outside its neighbourhood's denoised
/// range before the clamp pulls it in. Ordinary texture stays below it and
/// passes untouched, so only isolated spikes move; a tighter margin reshapes
/// enough pixels to shift the Auto profile fit (#1627 banding gate).
const DESPECKLE_MARGIN: f32 = 0.005;

/// Neighbours beyond the widened range on a pixel's own side that let it keep
/// its add-back; one is not enough to hold the Auto fit's reference budgets.
const DESPECKLE_SUPPORT: usize = 2;

/// Output rows per parallel band; each band upsamples one extra row above and
/// below for the clamp's 3×3 range and support test.
const BAND_ROWS: usize = 32;

/// The origin to filter a sensor-order buffer at `origin` in a developed
/// frame of `frame` pixels with, so its 2×2 blocks are the blocks of the
/// upright frame `orientation` produces. Reversing an odd-length axis moves
/// every block boundary by one pixel; transposing swaps the axes, which the
/// square blocks do not notice.
pub fn upright_grid_origin(
    orientation: ExifOrientation,
    frame: (u32, u32),
    origin: (i32, i32),
) -> (i32, i32) {
    use ExifOrientation::*;
    let reversed_x = matches!(
        orientation,
        HorizontalFlip | Rotate180 | Transverse | Rotate270
    );
    let reversed_y = matches!(
        orientation,
        VerticalFlip | Rotate180 | Rotate90 | Transverse
    );
    let shift = |reversed: bool, len: u32| i32::from(reversed) * (len % 2) as i32;
    (
        origin.0 + shift(reversed_x, frame.0),
        origin.1 + shift(reversed_y, frame.1),
    )
}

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

/// Rows `r - 1 ..= r + 1` of a band, each `w` long: the upsampled denoised
/// plane and the add-back, the pre-clamp value.
struct Window<'a> {
    denoised: &'a [f32],
    added: &'a [f32],
    w: usize,
}

impl Window<'_> {
    /// The add-back at column `c`, pulled `strength` of the way into the 3×3
    /// denoised range widened by [`DESPECKLE_MARGIN`] unless
    /// [`DESPECKLE_SUPPORT`] in-frame neighbours lie beyond it on the same
    /// side; a non-finite neighbour never counts. A non-finite value, or a
    /// neighbourhood with no finite denoised sample (a NaN or infinite sensel
    /// nearby), is left alone for the endcap scrub, exactly as before the
    /// clamp existed.
    fn despeckle(&self, c: usize, rows: [bool; 3], strength: f32) -> f32 {
        let value = self.added[self.w + c];
        let Some((lo, hi)) = self.range(c) else {
            return value;
        };
        let (lo, hi) = (lo - DESPECKLE_MARGIN, hi + DESPECKLE_MARGIN);
        let side = |v: f32| (v > hi) as i8 - (v < lo) as i8;
        let own = side(value);
        if !value.is_finite() || own == 0 {
            return value;
        }
        let support = (0..9)
            .filter(|&k| k != 4 && rows[k / 3])
            .filter_map(|k| {
                self.column(c, k % 3)
                    .map(|col| self.added[(k / 3) * self.w + col])
            })
            .filter(|&v| v.is_finite() && side(v) == own)
            .count();
        if support >= DESPECKLE_SUPPORT {
            value
        } else {
            value + strength * (value.clamp(lo, hi) - value)
        }
    }

    /// Column `c - 1 + dc`, or `None` past the buffer edge.
    fn column(&self, c: usize, dc: usize) -> Option<usize> {
        (c + dc).checked_sub(1).filter(|&col| col < self.w)
    }

    /// Range of the finite denoised samples over columns `c - 1 ..= c + 1`,
    /// edge-replicated.
    fn range(&self, c: usize) -> Option<(f32, f32)> {
        let cols = [c.saturating_sub(1), c, (c + 1).min(self.w - 1)];
        (0..9)
            .map(|k| self.denoised[(k / 3) * self.w + cols[k % 3]])
            .filter(|v| v.is_finite())
            .fold(None, |range, v| match range {
                None => Some((v, v)),
                Some((lo, hi)) => Some((f32::min(lo, v), f32::max(hi, v))),
            })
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
            let row_of = |k: usize| (first + k).saturating_sub(1).min(h - 1);
            let lines = |f: &dyn Fn(usize, usize) -> f32| -> Vec<f32> {
                (0..count + 2)
                    .flat_map(|k| (0..w).map(move |c| (row_of(k), c)))
                    .map(|(r, c)| f(r, c))
                    .collect()
            };
            let plane_lines = |den: &[f32], noisy: &[f32], native: &[f32]| {
                let denoised = lines(&|r, c| sample(den, stride, x, y, c, r));
                let added = lines(&|r, c| {
                    sample(den, stride, x, y, c, r)
                        + residual_weight * (native[r * w + c] - sample(noisy, stride, x, y, c, r))
                });
                (denoised, added)
            };
            let (den_lines_a, added_a) = plane_lines(&den_a, &half_a, &a_plane);
            let (den_lines_b, added_b) = plane_lines(&den_b, &half_b, &b_plane);
            for (k, row) in rows.chunks_exact_mut(w).enumerate() {
                let r = first + k;
                let in_frame = [r > 0, true, r + 1 < h];
                let window = |denoised: &'_ [f32], added: &'_ [f32]| {
                    let span = k * w..(k + 3) * w;
                    (denoised[span.clone()].to_vec(), added[span].to_vec())
                };
                let ((da, aa), (db, ab)) = (
                    window(&den_lines_a, &added_a),
                    window(&den_lines_b, &added_b),
                );
                let (wa, wb) = (
                    Window {
                        denoised: &da,
                        added: &aa,
                        w,
                    },
                    Window {
                        denoised: &db,
                        added: &ab,
                        w,
                    },
                );
                for (c, dst) in row.iter_mut().enumerate() {
                    *dst = oklab_to_rec2020([
                        l_plane[r * w + c],
                        wa.despeckle(c, in_frame, strength),
                        wb.despeckle(c, in_frame, strength),
                    ]);
                }
            }
        });
}

#[cfg(test)]
#[path = "noise_reduction_half_res_tests.rs"]
mod tests;
