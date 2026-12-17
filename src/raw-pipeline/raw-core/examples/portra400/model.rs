//! Offline effective-record model for #6529. Kodak E-4050 (January 2025),
//! p.4 daylight Status M graph, sampled every 10 raster columns at 1200px
//! page height. Approximate readings, uncertainty about 0.02 density units.
//! Treat normalized Status M responses as effective development fractions.
//! The scanner calibrates its neutral ramp against the same approximation.
use raw_core::portra400::scanner::{balance_grain, coverage, Scanner};
use rayon::prelude::*;
use std::array::from_fn;
use std::f64::consts::LN_10;

use raw_core::portra400::curves::{density, GRAY};

fn rate(value: f64) -> f64 {
    let root = value.hypot(2e-8);
    if value < 0.0 {
        2e-16 / (root - value)
    } else {
        (value + root) * 0.5
    }
}

fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

fn developed(key: u32, sites: u32, p: f64) -> f64 {
    // Threshold each site against the same probability. Moving the
    // half-bin comparison outside the loop lets LLVM vectorize the hash.
    let cutoff = p * 4294967296.0 - 0.5;
    if cutoff >= u32::MAX as f64 {
        return 1.;
    }
    let threshold = cutoff.ceil() as u32;
    let count: u32 = (0..sites)
        .map(|i| u32::from(mix(key.wrapping_add(i)) < threshold))
        .sum();
    count as f64 / sites as f64
}

// Each subcell contributes an independent binomial developed fraction.
// E[10^(-span B/N)] follows from the binomial generating function.
#[cfg(test)]
fn expected_transmission(span: f64, sites: u32, p: f64) -> f64 {
    let n = sites as f64;
    (n * (p * (-LN_10 * span / n).exp_m1()).ln_1p()).exp()
}

#[derive(Clone, Copy, Default)]
pub struct Scan {
    pub mean_density: [f32; 3],
    pub grains: [f32; 3],
    pub mean_scan: [f32; 3],
}

pub struct Model {
    pub cloud_um: f64,
    pub sites: u32,
    pub seed: u32,
    pub subcells: u32,
}

// A normalized, truncated Gaussian on the film gate. Interior samples
// share the same single-site transmission factors across the whole frame.
struct Tap {
    weight: f64,
    single_site: [[f64; 3]; 3],
}

fn site_factors(scanner: &Scanner, weight: f64, n: f64) -> [[f64; 3]; 3] {
    scanner
        .absorption
        .map(|band| band.map(|a| (-LN_10 * a * weight / n).exp_m1()))
}

#[derive(Default, Clone, Copy)]
struct Negative {
    sum: [f64; 3],
    scan: Scan,
}

impl Model {
    pub fn scan(&self, pixels: &[[f32; 3]], width: u32, ev: f64) -> Vec<Scan> {
        let scanner = Scanner::new();
        let width = width as usize;
        let height = pixels.len() / width;
        let edge = width.max(height);
        let kernel = super::footprint::kernel(self.cloud_um, edge);
        let radius = kernel.len() - 1;
        let grain_gain = super::footprint::grain_gain(self.cloud_um, edge, &kernel);
        let norm = 2. * kernel.iter().sum::<f64>() - 1.;
        let n = self.sites as f64;
        let taps: Vec<Vec<Tap>> = kernel
            .iter()
            .map(|a| {
                kernel
                    .iter()
                    .map(|b| {
                        let weight = a * b / (norm * norm);
                        Tap {
                            weight,
                            single_site: site_factors(&scanner, weight, n),
                        }
                    })
                    .collect()
            })
            .collect();
        let gain = ev.exp2() / 0.18;
        let probabilities: Vec<[f64; 3]> = pixels
            .par_iter()
            .map(|pixel| {
                let records = scanner.response.mul_vec(*pixel);
                from_fn(|c| {
                    let h = rate(records[c] as f64 * gain) / rate(1.);
                    coverage(density(GRAY + h.log10(), c), c)
                })
            })
            .collect();
        let mut negatives = vec![Negative::default(); pixels.len()];
        for cell in 0..self.subcells {
            let streams: [u32; 3] = from_fn(|c| mix(self.seed ^ (cell * 3 + c as u32)));
            let fractions: Vec<[f64; 3]> = probabilities
                .par_iter()
                .enumerate()
                .map(|(i, p)| {
                    let position = (i % width) as u32 | (((i / width) as u32) << 16);
                    from_fn(|c| developed(mix(streams[c] ^ position), self.sites, p[c]))
                })
                .collect();
            negatives
                .par_iter_mut()
                .enumerate()
                .for_each(|(index, negative)| {
                    let x = index % width;
                    let y = index / width;
                    let rows = y.saturating_sub(radius)..=(y + radius).min(height - 1);
                    let cols = x.saturating_sub(radius)..=(x + radius).min(width - 1);
                    let edge =
                        x < radius || y < radius || x + radius >= width || y + radius >= height;
                    let correction = if edge {
                        let vertical = rows.clone().map(|j| kernel[j.abs_diff(y)]).sum::<f64>();
                        let horizontal = cols.clone().map(|i| kernel[i.abs_diff(x)]).sum::<f64>();
                        norm * norm / (vertical * horizontal)
                    } else {
                        1.
                    };
                    let mut actual = [0.; 3];
                    let mut mean = [0.; 3];
                    let mut product = [1f64; 3];
                    for j in rows {
                        for i in cols.clone() {
                            let offset = j * width + i;
                            let tap = &taps[j.abs_diff(y)][i.abs_diff(x)];
                            let w = tap.weight * correction;
                            for c in 0..3 {
                                actual[c] += w * fractions[offset][c];
                            }
                            if cell == 0 {
                                let p = probabilities[offset];
                                for c in 0..3 {
                                    mean[c] += w * p[c];
                                }
                                // E[T] = product over independent records and
                                // neighbours of (1+p*(exp(-ln(10)*a*w/N)-1))^N.
                                let factors = if edge {
                                    site_factors(&scanner, w, n)
                                } else {
                                    tap.single_site
                                };
                                for band in 0..3 {
                                    for c in 0..3 {
                                        product[band] *= 1. + p[c] * factors[band][c];
                                    }
                                }
                            }
                        }
                    }
                    let absorb = |f: [f64; 3]| {
                        scanner
                            .absorption
                            .map(|a| a[0] * f[0] + a[1] * f[1] + a[2] * f[2])
                    };
                    if cell == 0 {
                        negative.scan.mean_density = scanner.positive(absorb(mean));
                        negative.scan.mean_scan = scanner.positive(product.map(|v| -n * v.log10()));
                    }
                    // Mix dye densities before averaging transmitted light.
                    for (sum, d) in negative.sum.iter_mut().zip(absorb(actual)) {
                        *sum += (-LN_10 * d).exp();
                    }
                    if cell + 1 == self.subcells {
                        let sampled = scanner
                            .positive(negative.sum.map(|s| -(s / self.subcells as f64).log10()));
                        let expected = negative.scan.mean_scan;
                        let balanced = balance_grain(expected, sampled);
                        negative.scan.grains = if grain_gain == 1. {
                            balanced
                        } else {
                            from_fn(|c| expected[c] + grain_gain * (balanced[c] - expected[c]))
                        };
                    }
                });
        }
        negatives
            .into_iter()
            .map(|negative| negative.scan)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_core::portra400::curves::CURVES;
    #[test]
    fn curve_and_probability_are_monotone() {
        for c in 0..3 {
            assert!(CURVES.windows(2).all(|pair| pair[1][c] >= pair[0][c]));
        }
        for key in 0..100 {
            assert!(developed(key, 64, 0.3) <= developed(key, 64, 0.6));
        }
        assert!(rate(-1.) > 0.);
        assert!((density(GRAY, 0) - 0.82).abs() < 0.02);
    }
    #[test]
    fn analytic_scan_matches_site_average() {
        let mean = (0..50000)
            .map(|key| 10f64.powf(-2. * developed(mix(key), 32, 0.4)))
            .sum::<f64>()
            / 50000.;
        assert!((mean - expected_transmission(2., 32, 0.4)).abs() < 0.001);
        assert!(mean > 10f64.powf(-0.8));
    }
    #[test]
    fn analytical_dye_mix_matches_independent_binomial_records() {
        let scanner = Scanner::new();
        let model = Model {
            sites: 32,
            seed: 12,
            subcells: 4,
            cloud_um: 0.,
        };
        let pixels = [[0.46, 0.2, 0.13], [0.18; 3], [0.09, 0.22, 0.36]];
        let scans = model.scan(&pixels, 3, 0.);
        for (pixel, scan) in pixels.into_iter().zip(scans) {
            let h = scanner.response.mul_vec(pixel);
            let d = scanner.absorption.map(|band| {
                let transmission: f64 = (0..3)
                    .map(|c| {
                        let exposure = GRAY + (rate(f64::from(h[c]) / 0.18) / rate(1.)).log10();
                        expected_transmission(
                            band[c],
                            model.sites,
                            coverage(density(exposure, c), c),
                        )
                    })
                    .product();
                -transmission.log10()
            });
            let expected = scanner.positive(d);
            for (actual, target) in scan.mean_scan.into_iter().zip(expected) {
                assert!((actual - target).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn scanned_highlights_stay_neutral_through_grain_and_diffusion() {
        let model = Model {
            sites: 512,
            seed: 0,
            subcells: 4,
            cloud_um: 20.,
        };
        // Same gate pitch as the preview, including truncated boundary kernels.
        let pixels = vec![[0.8; 3]; 1024 * 3];
        for ev in [0., 2., 4.] {
            let scans = model.scan(&pixels, 1024, ev);
            let mut sums = [0f64; 3];
            for scan in scans {
                for (sum, v) in sums.iter_mut().zip(scan.grains) {
                    *sum += f64::from(v);
                }
                for v in scan.mean_density {
                    assert!((v / scan.mean_density[1] - 1.).abs() < 1e-5);
                }
            }
            for sum in sums {
                assert!((sum / sums[1] - 1.).abs() < 0.01);
            }
        }
    }

    #[test]
    fn saturated_and_signed_inputs_are_finite() {
        let model = Model {
            sites: 1,
            seed: 0,
            subcells: 1,
            cloud_um: 0.,
        };
        let pixels = [
            [0.; 3],
            [-0.1, 0.3, 2.],
            [1000., 0., 0.],
            [0., 1000., 0.],
            [0., 0., 1000.],
        ];
        for scan in model.scan(&pixels, 5, 4.) {
            assert!([scan.mean_density, scan.mean_scan, scan.grains]
                .into_iter()
                .flatten()
                .all(f32::is_finite));
        }
    }

    #[test]
    fn neutral_anchor_and_repeatability() {
        let model = Model {
            cloud_um: 4.,
            sites: 50,
            seed: 42,
            subcells: 4,
        };
        let pixels = [[0.18; 3]; 20];
        let a = model.scan(&pixels, 5, 0.);
        let b = model.scan(&pixels, 5, 0.);
        for (left, right) in a.iter().zip(b) {
            assert_eq!(left.grains, right.grains);
            assert!(left.mean_density.iter().all(|x| (x - 0.18).abs() < 1e-6));
        }
    }
}
