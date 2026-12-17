//! Chart digitizations and effective scan transforms. See film-simulation-sources.md.
//! Stable 1-based FFI codes in featured order. Never reuse a persisted ID.
use super::{curves, field, Footprint};
use std::{array::from_fn, sync::OnceLock};

pub const IDS: [&str; 10] = [
    super::ID,
    "sim_ektar_100_135_c41_v1",
    "sim_portra_800_135_c41_v1",
    "sim_portra_160_135_c41_v1",
    "sim_tri_x_400_135_d76_v1",
    "sim_hp5_plus_135_hc_v1",
    "sim_t_max_100_135_d76_v1",
    "sim_provia_100f_135_e6_v1",
    "sim_velvia_50_135_e6_v1",
    "sim_2383_portra_400_ecp2d_v1",
];

pub fn code(id: &str) -> Option<u32> {
    IDS.iter().position(|v| *v == id).map(|i| i as u32 + 1)
}

pub fn id(code: u32) -> Option<&'static str> {
    IDS.get(code.checked_sub(1)? as usize).copied()
}

type Rgb = [f32; 3];
// Approximate RGB optical densities at 0.5 log H intervals, except the
// steeper print stock (0.25). Graph endpoints held at the measured limits.
#[rustfmt::skip]
const EKTAR: &[Rgb] = &[
    [0.21,0.63,0.85],[0.22,0.65,0.90],[0.32,0.77,1.14],[0.56,1.06,1.50],
    [0.85,1.35,1.80],[1.13,1.65,2.14],[1.40,1.91,2.45],[1.65,2.16,2.74],[1.86,2.36,2.98],
];
#[rustfmt::skip]
const P800: &[Rgb] = &[
    [0.30,0.70,1.02],[0.33,0.74,1.05],[0.47,0.94,1.26],[0.71,1.21,1.55],
    [0.96,1.47,1.84],[1.21,1.72,2.15],[1.47,1.98,2.46],[1.72,2.23,2.75],[1.94,2.39,2.95],
];
#[rustfmt::skip]
const P160: &[Rgb] = &[
    [0.21,0.62,0.84],[0.22,0.64,0.87],[0.35,0.79,1.09],[0.59,1.06,1.37],
    [0.85,1.31,1.66],[1.11,1.58,1.97],[1.37,1.85,2.28],[1.60,2.10,2.60],[1.79,2.36,2.91],
];
// F-4017 p9, 8 min large tank. HP5 Nov 2018 p5, HC 1+31 6.5 min.
// F-4016 p8, 7.5 min small tank. All at 20 C.
const TRI_X: &[Rgb] = &[
    [0.30; 3], [0.36; 3], [0.52; 3], [0.81; 3], [1.10; 3], [1.42; 3], [1.75; 3], [2.00; 3],
];
const HP5: &[Rgb] = &[
    [0.18; 3], [0.18; 3], [0.26; 3], [0.47; 3], [0.79; 3], [1.10; 3], [1.42; 3], [1.73; 3],
    [2.04; 3],
];
const TMX: &[Rgb] = &[
    [0.21; 3], [0.22; 3], [0.27; 3], [0.52; 3], [0.87; 3], [1.24; 3], [1.55; 3], [1.87; 3],
    [2.16; 3],
];
#[rustfmt::skip]
const PROVIA: &[Rgb] = &[
    [3.29,3.42,3.34],[3.28,3.42,3.33],[3.16,3.32,3.20],[2.75,2.86,2.78],
    [1.87,1.89,1.88],[1.00,1.01,1.00],[0.35,0.35,0.35],[0.12,0.11,0.11],[0.09,0.09,0.09],
];
#[rustfmt::skip]
const VELVIA: &[Rgb] = &[
    [3.34,3.80,3.70],[3.33,3.76,3.66],[3.27,3.62,3.49],[2.80,2.72,2.67],
    [1.58,1.52,1.54],[0.79,0.74,0.76],[0.34,0.31,0.32],[0.16,0.16,0.16],[0.16,0.16,0.16],
];
// 2383 Status A, log printer exposure -0.5 through 2.5.
#[rustfmt::skip]
const PRINT: &[Rgb] = &[
    [0.02,0.03,0.11],[0.02,0.04,0.16],[0.03,0.12,0.40],[0.08,0.33,0.96],
    [0.21,0.94,2.08],[0.58,1.84,3.28],[1.35,2.82,3.87],[2.42,3.60,4.04],
    [3.36,3.97,4.09],[3.88,4.08,4.10],[4.06,4.10,4.10],[4.10;3],[4.10;3],
];

fn interpolate(rows: &[Rgb], x: f32) -> Rgb {
    let t = x.clamp(0., (rows.len() - 1) as f32);
    let i = (t as usize).min(rows.len() - 2);
    from_fn(|c| rows[i][c] + (t - i as f32) * (rows[i + 1][c] - rows[i][c]))
}

fn print_density(log_h: f32) -> Rgb {
    from_fn(|c| {
        // Invert each print record at Kodak H-387's LAD patch, then attenuate
        // the printer light by the change in the Portra 400 negative density.
        let aim = [1.09, 1.06, 1.03][c];
        let i = PRINT.partition_point(|d| d[c] < aim) - 1;
        let light = i as f32 + (aim - PRINT[i][c]) / (PRINT[i + 1][c] - PRINT[i][c]);
        let delta =
            curves::density(curves::GRAY + log_h as f64, c) - curves::density(curves::GRAY, c);
        interpolate(PRINT, light - 4. * delta as f32)[c]
    })
}

// Two metadata rows then 65 quarter-stop samples (-8 to +8 EV).
// Same bytes feed Rust and the pooled WGSL storage buffer.
pub type Table = [[f32; 4]; 67];
struct Profile {
    chart: &'static [Rgb],
    gray_index: f32,
    // Scanner gamma (negative), transmission exponent (reversal/print).
    scale: f32,
    // Positive for colour saturation, zero for silver.
    saturation: f32,
    spread: f32,
    sigma: f32,
    weights: Rgb,
}

impl Profile {
    fn bake(&self) -> Table {
        let record = |h| {
            if self.chart.is_empty() {
                print_density(h)
            } else {
                interpolate(self.chart, self.gray_index + 2. * h)
            }
        };
        let gray = record(0.);
        let low = record(-3.);
        let high = record(3.);
        from_fn(|i| match i {
            0 => [
                self.weights[0],
                self.weights[1],
                self.weights[2],
                self.saturation,
            ],
            1 => [self.spread, 0., 0., 0.],
            _ => {
                let ev = (i as f32 - 34.) * 0.25;
                let d = record(ev * std::f32::consts::LOG10_2);
                let delta: Rgb =
                    from_fn(|c| (d[c] - gray[c]) * self.scale * std::f32::consts::LOG2_10);
                let mean = delta.iter().sum::<f32>() / 3.;
                // Neutral wedge balancing suppresses colour casts near the toe.
                let stops: Rgb = delta.map(|v| mean + 0.15 * (v - mean));
                let p = ((d[1] - low[1]) / (high[1] - low[1])).clamp(0., 1.);
                let noise = self.sigma * (4. * p * (1. - p)).sqrt();
                [stops[0], stops[1], stops[2], noise]
            }
        })
    }
}

pub fn table(code: u32) -> Option<&'static Table> {
    static TABLES: OnceLock<[Table; 9]> = OnceLock::new();
    if !(2..=10).contains(&code) {
        return None;
    }
    let tables = TABLES.get_or_init(|| {
        let color = crate::color::matrices::M_REC2020_TO_XYZ_D65.0[1];
        // Gray indices, scan contrasts, effective panchromatic weights and
        // texture are estimates. Source notes list chart coordinates.
        [
            (EKTAR, 3.9, 1.79, 1.15, 14., 0.026, color),
            (P800, 3.6, 1.80, 0.97, 25., 0.064, color),
            (P160, 4.0, 1.76, 0.99, 16., 0.032, color),
            (TRI_X, 3.3, 1.75, 0., 26., 0.078, [0.24, 0.56, 0.20]),
            (HP5, 4.2, 1.57, 0., 24., 0.070, [0.27, 0.55, 0.18]),
            (TMX, 3.9, 1.49, 0., 13., 0.032, [0.29, 0.58, 0.13]),
            (PROVIA, 4.45, -0.68, 1.05, 14., 0.032, color),
            (VELVIA, 4.05, -0.65, 1.18, 15., 0.036, color),
            (&[][..], 0., -0.58, 1.08, 19., 0.045, color),
        ]
        .map(
            |(chart, gray_index, scale, saturation, spread, sigma, weights)| {
                Profile {
                    chart,
                    gray_index,
                    scale,
                    saturation,
                    spread,
                    sigma,
                    weights,
                }
                .bake()
            },
        )
    });
    Some(&tables[code as usize - 2])
}

pub fn render(table: &Table, rgb: Rgb, x: u32, y: u32, frame: Footprint, gain: f32) -> Rgb {
    let [r, g, b, sat] = table[0];
    let luma = r * rgb[0] + g * rgb[1] + b * rgb[2];
    let sample = |light: f32, c: usize| {
        let t = (32. + 4. * (light.max(1e-8) / 0.18).log2()).clamp(0., 64.);
        let i = (t as usize).min(63);
        table[i + 2][c] + (t - i as f32) * (table[i + 3][c] - table[i + 2][c])
    };
    let sigma = sample(luma, 3) * gain;
    let noise = if sigma == 0. {
        [0.; 3]
    } else {
        let pitch = 36000. / frame.long_edge.max(1.);
        let spread = table[1][0];
        let scale = ((36000.0f32 / 2048.).powi(2) + 4. * spread * spread).sqrt()
            / (pitch * pitch + 4. * spread * spread).sqrt();
        let fx = (frame.origin[0] + x as f32 + 0.5) * pitch / pitch.max(spread);
        let fy = (frame.origin[1] + y as f32 + 0.5) * pitch / pitch.max(spread);
        let mono = field(fx, fy, 3);
        if sat == 0. {
            [mono * sigma * scale; 3]
        } else {
            from_fn(|c| (mono + 0.15 * field(fx, fy, c as u32)) * sigma * scale)
        }
    };
    if sat == 0. {
        return [0.18 * (sample(luma, 0) + noise[0]).exp2(); 3];
    }
    let stops: Rgb = from_fn(|c| sample(rgb[c], c));
    let pivot = r * stops[0] + g * stops[1] + b * stops[2];
    from_fn(|c| 0.18 * (pivot + sat * (stops[c] - pivot) + noise[c]).exp2())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codes_are_bijective_and_exclude_old_luts() {
        for (index, key) in IDS.iter().enumerate() {
            assert_eq!(code(key), Some(index as u32 + 1));
            assert_eq!(id(index as u32 + 1), Some(*key));
        }
        for key in crate::featured_film_looks::FEATURED_FILM_LOOK_IDS {
            assert_eq!(code(key), None);
        }
        assert_eq!(id(0), None);
        assert_eq!(id(11), None);
    }

    #[test]
    fn printer_times_negative_gray_to_lad() {
        for (d, target) in print_density(0.).into_iter().zip([1.09, 1.06, 1.03]) {
            assert!((d - target).abs() < 1e-5);
        }
    }

    #[test]
    fn scans_are_monotonic_distinct_and_anchored() {
        let frame = Footprint::full_frame(4096, 2730);
        let mut fingerprints = std::collections::HashSet::new();
        for stock in 2..=10 {
            let t = table(stock).unwrap();
            let mut prior = [0.; 3];
            for step in -40..=40 {
                let light = 0.18 * (step as f32 / 4.).exp2();
                let next = render(t, [light; 3], 10, 20, frame, 0.);
                for c in 0..3 {
                    assert!(
                        next[c].is_finite() && next[c] >= prior[c] - 1e-5,
                        "stock {stock} step {step}"
                    );
                    if step == 0 {
                        assert!((next[c] - 0.18).abs() < 1e-5);
                    }
                }
                prior = next;
            }
            let rgb = [0.4, 0.14, 0.06];
            let smooth = render(t, rgb, 0, 0, frame, 0.);
            let grain = render(t, rgb, 0, 0, frame, 1.8);
            assert!(fingerprints.insert(smooth.map(f32::to_bits)));
            assert_ne!(smooth, grain);
            assert_eq!(
                grain[0] == grain[1] && grain[1] == grain[2],
                (5..=7).contains(&stock)
            );
            assert_eq!(grain, render(t, rgb, 0, 0, frame, 1.8));
        }
    }
}
