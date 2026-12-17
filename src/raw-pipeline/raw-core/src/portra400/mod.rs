//! Scene-referred 35 mm Portra 400 approximation (#6529).
//!
//! The renderer uses the study's daylight records and effective scanner.
//! On a locally uniform field, a second-order transmission estimate
//! replaces individual binomial draws and Gaussian dye convolution.

pub mod curves;
pub mod scanner;
pub mod stocks;

use crate::{math::Matrix3, types::adjustment::AdjustmentModel};
use curves::{CURVES, GRAY, LAST, START, STEP};
use scanner::{balance_grain, Scanner};
use std::{array::from_fn, sync::OnceLock};

pub const ID: &str = "sim_portra_400_135_c41_v1";
pub const DEFAULT_GRAIN: f32 = 1.46;
pub const MAX_GRAIN: f32 = 2.92;
pub const DEFAULT_GAIN: f32 = 1.8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub code: u32,
    pub strength: f32,
    pub grain: f32,
}

impl Settings {
    pub fn from_model(model: &AdjustmentModel) -> Option<Self> {
        let code = stocks::code(&model.film_look)?;
        (model.film_strength > 0.0).then(|| Self {
            code,
            strength: (model.film_strength / 100.0).min(1.0),
            grain: model.film_grain,
        })
    }

    pub fn gain(self) -> f32 {
        if self.grain.is_finite() {
            self.grain.clamp(0.0, MAX_GRAIN) * (DEFAULT_GAIN / DEFAULT_GRAIN)
        } else {
            DEFAULT_GAIN
        }
    }
}

/// Coordinates of the output's pixel footprint on a 36 mm gate. Origin
/// and scale are independent of the tile size so overlap evaluates the same field.
#[derive(Clone, Copy, Debug)]
pub struct Footprint {
    pub origin: [f32; 2],
    pub long_edge: f32,
}

impl Footprint {
    pub fn full_frame(width: u32, height: u32) -> Self {
        Self {
            origin: [0.0; 2],
            long_edge: width.max(height).max(1) as f32,
        }
    }
}

struct Coefficients {
    response: Matrix3,
    absorption: Matrix3,
    unmix: Matrix3,
    to_rec2020: Matrix3,
    coverage: [[f32; 3]; LAST + 1],
    neutral: [[f32; 3]; LAST + 1],
    stops: [f32; LAST + 1],
}

fn coefficients() -> &'static Coefficients {
    static COEFFS: OnceLock<Coefficients> = OnceLock::new();
    COEFFS.get_or_init(|| {
        let scanner = Scanner::new();
        Coefficients {
            response: scanner.response,
            absorption: Matrix3(scanner.absorption.map(|row| row.map(|v| v as f32))),
            unmix: scanner.unmix,
            to_rec2020: scanner.to_rec2020,
            coverage: CURVES.map(|row| from_fn(|i| scanner::coverage(row[i], i) as f32)),
            neutral: scanner.neutral.map(|row| row.map(|v| v as f32)),
            stops: scanner.stops.map(|v| v as f32),
        }
    })
}

fn hash(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846ca68b);
    value ^ (value >> 16)
}

fn normal_site(x: i32, y: i32, channel: u32) -> f32 {
    let bits = hash(hash(x as u32) ^ (y as u32).wrapping_mul(0x9e3779b9) ^ channel);
    // Add four independent byte uniforms. This standardized sum is a
    // bounded approximation to a normal draw and needs only one hash.
    let sum = (bits & 255) + ((bits >> 8) & 255) + ((bits >> 16) & 255) + (bits >> 24);
    (sum as f32 - 510.0) * 0.006765875
}

fn field(x: f32, y: f32, channel: u32) -> f32 {
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let (ix, iy) = (ix as i32, iy as i32);
    let lerp = |a, b, t| a + (b - a) * t;
    let a = lerp(
        normal_site(ix, iy, channel),
        normal_site(ix + 1, iy, channel),
        fx,
    );
    let b = lerp(
        normal_site(ix, iy + 1, channel),
        normal_site(ix + 1, iy + 1, channel),
        fx,
    );
    // Normalize the variance of the bilinear weights at this phase.
    let rms = ((fx * fx + (1.0 - fx).powi(2)) * (fy * fy + (1.0 - fy).powi(2))).sqrt();
    lerp(a, b, fy) / rms
}

fn positive(coeff: &Coefficients, density: [f32; 3]) -> [f32; 3] {
    let stops = from_fn(|c| {
        let hi = coeff
            .neutral
            .partition_point(|row| row[c] < density[c])
            .clamp(1, LAST);
        let lo = hi - 1;
        let t = (density[c] - coeff.neutral[lo][c]) / (coeff.neutral[hi][c] - coeff.neutral[lo][c]);
        coeff.stops[lo] + t * (coeff.stops[hi] - coeff.stops[lo])
    });
    coeff
        .to_rec2020
        .mul_vec(coeff.unmix.mul_vec(stops).map(|s| 0.18 * s.exp2()))
}

/// Simulate a single scene-linear pixel before tone mapping.
pub fn scene_pixel(rgb: [f32; 3], x: u32, y: u32, footprint: Footprint, gain: f32) -> [f32; 3] {
    let coeff = coefficients();
    let response = coeff.response.mul_vec(rgb);
    let p: [f32; 3] = from_fn(|c| {
        let log_h = GRAY as f32 + (response[c].max(1e-8) / 0.18).log10();
        let position = ((log_h - START as f32) / STEP as f32).clamp(0.0, LAST as f32);
        let lo = (position as usize).min(LAST - 1);
        coeff.coverage[lo][c]
            + (position - lo as f32) * (coeff.coverage[lo + 1][c] - coeff.coverage[lo][c])
    });
    let density = coeff.absorption.mul_vec(p);
    let variance = p.map(|value| value * (1.0 - value) / 512.0);
    let expected_density = from_fn(|band| {
        let row = coeff.absorption.0[band];
        // Second cumulant of -log10(E[10^-D]), using 512 virtual sites.
        density[band]
            - 0.5
                * std::f32::consts::LN_10
                * (row[0] * row[0] * variance[0]
                    + row[1] * row[1] * variance[1]
                    + row[2] * row[2] * variance[2])
    });
    let expected = positive(coeff, expected_density);
    if gain == 0.0 {
        return expected;
    }
    let pitch = 36_000.0 / footprint.long_edge.max(1.0);
    let spread = 20.0;
    let lattice_step = pitch.max(spread);
    let strength = ((36_000.0f32 / 2048.0).powi(2) + 4.0 * spread * spread).sqrt()
        / (pitch * pitch + 4.0 * spread * spread).sqrt();
    let fx = (footprint.origin[0] + x as f32 + 0.5) * pitch / lattice_step;
    let fy = (footprint.origin[1] + y as f32 + 0.5) * pitch / lattice_step;
    // Match the effective noise of four sampled subcells plus the
    // reference Gaussian blur. This is a fit to the prototype footprint.
    let developed = from_fn(|c| variance[c].sqrt() * field(fx, fy, c as u32) * (0.14 * strength));
    let delta = coeff.absorption.mul_vec(developed);
    let sampled = positive(coeff, from_fn(|c| expected_density[c] + delta[c]));
    let balanced = balance_grain(expected, sampled);
    from_fn(|c| expected[c] + gain * (balanced[c] - expected[c]))
}

mod shader_constants;
pub use shader_constants::shader_constants;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matched_crop_evaluates_the_same_grain_field() {
        let full = Footprint::full_frame(2048, 1365);
        let tile = Footprint {
            origin: [120.0, 180.0],
            ..full
        };
        let input = [0.18, 0.13, 0.10];
        assert_eq!(
            scene_pixel(input, 121, 182, full, DEFAULT_GAIN),
            scene_pixel(input, 1, 2, tile, DEFAULT_GAIN)
        );
        assert_ne!(
            scene_pixel(input, 121, 182, full, DEFAULT_GAIN),
            scene_pixel(input, 121, 182, full, 0.0)
        );
    }

    #[test]
    fn zero_strength_and_old_lut_id_bypass_the_simulator() {
        let mut model = AdjustmentModel {
            film_look: ID.into(),
            film_strength: 0.0,
            ..Default::default()
        };
        assert!(Settings::from_model(&model).is_none());
        model.film_strength = 100.0;
        assert!((Settings::from_model(&model).unwrap().gain() - DEFAULT_GAIN).abs() < 1e-6);
        model.film_look = "color_negative_kodak_portra_400".into();
        assert!(Settings::from_model(&model).is_none());
    }
}
