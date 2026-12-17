//! Daylight spectral approximation for the offline study (#6529).
use super::curves::{density, CURVES, GRAY, LAST};
use crate::{color::matrices::M_REC2020_TO_XYZ_D65, math::Matrix3};
use std::array::from_fn;

// 400..680 nm at 20 nm intervals. D65, CIE 1931 2° XYZ (colour-science),
// then approximate log sensitivities read from Kodak E-4050 (Jan 2025)
// p.4 red, green, blue records. A dash on the plot contributes no light.
// These are effective samples at daylight, not camera spectral measurements.
const OFF: f32 = f32::NEG_INFINITY;
#[rustfmt::skip]
const BANDS: [(f32,[f32;3],[f32;3]);15] = [
    (82.755,[0.01431,0.000396,0.06785],[OFF,1.56,2.56]),
    (93.432,[0.13438,0.004,0.6456],[OFF,1.43,2.55]),
    (104.865,[0.34828,0.023,1.74706],[OFF,1.33,2.55]),
    (117.812,[0.2908,0.06,1.6692],[OFF,1.35,2.54]),
    (115.923,[0.09564,0.13902,0.81295],[OFF,1.65,2.36]),
    (109.354,[0.0049,0.323,0.272],[0.53,2.05,1.21]),
    (104.790,[0.06327,0.710,0.07825],[0.77,2.21,0.28]),
    (104.405,[0.2904,0.954,0.0203],[0.78,2.44,OFF]),
    (100.000,[0.5945,0.995,0.0039],[1.03,2.46,OFF]),
    (95.788,[0.9163,0.87,0.00165],[1.69,2.18,OFF]),
    (90.006,[1.0622,0.631,0.0008],[2.16,0.65,OFF]),
    (87.699,[0.85445,0.381,0.00019],[2.38,OFF,OFF]),
    (83.699,[0.4479,0.175,0.00002],[2.41,OFF,OFF]),
    (80.215,[0.1649,0.061,0.0],[2.51,OFF,OFF]),
    (78.284,[0.04677,0.017,0.0],[0.70,OFF,OFF]),
];

fn daylight_response() -> Matrix3 {
    // Reconstruct a piecewise-linear reflectance with knots at 450, 540,
    // 630 nm. Integrate the same basis through observer and stock, then
    // eliminate the three basis coefficients. Preserve the D65 neutral axis.
    let mut xyz = Matrix3([[0.; 3]; 3]);
    let mut film = xyz;
    for (i, (power, observer, logs)) in BANDS.iter().enumerate() {
        let nm = 400. + 20. * i as f32;
        let red = ((nm - 540.) / 90.).clamp(0., 1.);
        let blue = ((540. - nm) / 90.).clamp(0., 1.);
        for (k, weight) in [red, 1. - red - blue, blue].into_iter().enumerate() {
            for c in 0..3 {
                xyz.0[c][k] += power * weight * observer[c];
                film.0[c][k] += power * weight * 10f32.powf(logs[c]);
            }
        }
    }
    let response = film
        .mul_mat(&xyz.inverse().expect("independent spectral basis"))
        .mul_mat(&M_REC2020_TO_XYZ_D65);
    Matrix3(response.0.map(|row| {
        let white = row.iter().sum::<f32>();
        row.map(|v| v / white)
    }))
}

// Keep the measured luminance of each stochastic scan, but anchor its
// chromaticity to the expected scan of the same pixel. The scanner's
// inverse dye matrix otherwise amplifies independent site fluctuations.
// This fraction is a perceptual tuning choice for the study (#6529).
pub const GRAIN_CHROMA: f32 = 0.15;

pub fn balance_grain(expected: [f32; 3], sampled: [f32; 3]) -> [f32; 3] {
    let luminance = |pixel| crate::color::matrices::M_REC2020_TO_XYZ_D65.mul_vec(pixel)[1];
    let reference_y = luminance(expected);
    let sampled_y = luminance(sampled);
    // Near black or outside the positive cone a chromaticity ratio is
    // unstable. Apply an achromatic offset in that case.
    let peak = expected.into_iter().map(f32::abs).fold(0., f32::max);
    let same_colour = if reference_y > 1e-4 * peak && sampled_y > 0. {
        expected.map(|v| v * (sampled_y / reference_y))
    } else {
        let offset = (sampled_y - reference_y) / luminance([1.; 3]);
        expected.map(|v| v + offset)
    };
    from_fn(|c| same_colour[c] + GRAIN_CHROMA * (sampled[c] - same_colour[c]))
}

pub struct Scanner {
    pub response: Matrix3,
    pub absorption: [[f64; 3]; 3],
    pub(super) unmix: Matrix3,
    pub(super) to_rec2020: Matrix3,
    pub(super) neutral: [[f64; 3]; LAST + 1],
    pub(super) stops: [f64; LAST + 1],
}

pub fn coverage(d: f64, c: usize) -> f64 {
    (d - CURVES[0][c]) / (CURVES[LAST][c] - CURVES[0][c])
}

impl Scanner {
    pub fn new() -> Self {
        let response = daylight_response();
        // Effective narrow scanner bands 650/550/450 nm. E-4050 midscale
        // minus minimum diffuse density removes the clear base. The chart
        // gives only total absorption. The partition among dyes is a model
        // assumption, constrained to reproduce that total at midscale.
        let net = [1.00, 0.96, 1.06];
        let share = [[0.90, 0.08, 0.02], [0.08, 0.84, 0.08], [0.03, 0.12, 0.85]];
        let absorption: [[f64; 3]; 3] =
            from_fn(|s| from_fn(|c| net[s] * share[s][c] / coverage(density(GRAY, c), c)));
        let neutral = CURVES.map(|row| {
            absorption.map(|band| (0..3).map(|c| band[c] * coverage(row[c], c)).sum::<f64>())
        });
        // Map the whole neutral wedge to a single common tone scale. This
        // retains the toe and removes the old per-channel highlight drift.
        let avg = |h| (0..3).map(|c| density(h, c)).sum::<f64>() / 3.;
        let step = std::f64::consts::LOG10_2;
        let slope = (avg(GRAY + step) - avg(GRAY - step)) * 0.5;
        let stops = CURVES.map(|row| (row.iter().sum::<f64>() / 3. - avg(GRAY)) / slope);
        // Undo local cross-talk in log exposure at gray, leaving nonlinear
        // departures from the gray calibration in the colour response.
        let coupling = Matrix3(absorption.map(|band| {
            let gains: [f64; 3] = from_fn(|c| {
                band[c]
                    * (coverage(density(GRAY + step, c), c) - coverage(density(GRAY - step, c), c))
            });
            gains.map(|v| (v / gains.iter().sum::<f64>()) as f32)
        }));
        Self {
            response,
            absorption,
            to_rec2020: response.inverse().expect("independent spectral records"),
            unmix: coupling.inverse().expect("independent dye records"),
            neutral,
            stops,
        }
    }

    pub fn positive(&self, d: [f64; 3]) -> [f32; 3] {
        let stops = from_fn(|c| {
            let hi = self
                .neutral
                .partition_point(|row| row[c] < d[c])
                .clamp(1, LAST);
            let lo = hi - 1;
            let t = (d[c] - self.neutral[lo][c]) / (self.neutral[hi][c] - self.neutral[lo][c]);
            (self.stops[lo] + t * (self.stops[hi] - self.stops[lo])) as f32
        });
        // The positive is in the film record basis. Convert back to
        // scene-linear Rec.2020 after inversion, before the view transform.
        self.to_rec2020
            .mul_vec(self.unmix.mul_vec(stops).map(|s| 0.18 * s.exp2()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grain_preserves_luminance_and_limits_colour_speckles() {
        let y = |pixel| crate::color::matrices::M_REC2020_TO_XYZ_D65.mul_vec(pixel)[1];
        let sampled = [0.20, 0.15, 0.23];
        let neutral = balance_grain([0.18; 3], sampled);
        assert!((neutral[2] - neutral[1]).abs() < 0.015);
        for expected in [[0.; 3], [0.18; 3], [0.62, 0.21, 0.13], [-0.2, 0.01, 0.]] {
            let adjusted = balance_grain(expected, sampled);
            assert!((y(adjusted) - y(sampled)).abs() < 1e-6);
            assert_eq!(balance_grain(expected, expected), expected);
        }
        let tint = [0.5, 0.25, 0.125];
        let brighter = tint.map(|v| v * 2.);
        assert_eq!(balance_grain(tint, brighter), brighter);
    }

    #[test]
    fn full_neutral_wedge_stays_balanced_and_monotonic() {
        let scanner = Scanner::new();
        let white = scanner.response.mul_vec([1.; 3]);
        assert!(white.iter().all(|x| (x - 1.).abs() < 1e-6));
        let mut previous = 0.;
        for step in -80..=80 {
            let h = GRAY + step as f64 * 0.03;
            let densities = scanner
                .absorption
                .map(|band| (0..3).map(|c| band[c] * coverage(density(h, c), c)).sum());
            let rgb = scanner.positive(densities);
            assert!(
                rgb.iter().all(|v| (v / rgb[0] - 1.).abs() < 2e-6),
                "{h}: {rgb:?}"
            );
            assert!(rgb[0] >= previous);
            previous = rgb[0];
        }
    }

    #[test]
    fn all_dyes_contribute_to_each_band() {
        let scanner = Scanner::new();
        for (s, band) in scanner.absorption.iter().enumerate() {
            assert!(band.iter().all(|&a| a > 0.));
            let neutral: f64 = (0..3)
                .map(|c| band[c] * coverage(density(GRAY, c), c))
                .sum();
            assert!((neutral - [1., 0.96, 1.06][s]).abs() < 1e-6);
        }
    }
}
