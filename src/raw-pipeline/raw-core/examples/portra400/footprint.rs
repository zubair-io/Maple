//! Match the variance of an area-integrated film scan at different output
//! pitches. This scales the stochastic residual only. It cannot register
//! individual grain locations across distinct sampling grids.
pub const REFERENCE_EDGE: usize = 2048;
const GATE_UM: f64 = 36_000.;

pub fn kernel(cloud_um: f64, edge: usize) -> Vec<f64> {
    let sigma = cloud_um * edge as f64 / GATE_UM;
    let radius = (4. * sigma).ceil() as usize;
    let mut weights = Vec::with_capacity(radius + 1);
    weights.push(1.);
    weights.extend((1..=radius).map(|i| (-0.5 * (i as f64 / sigma).powi(2)).exp()));
    weights
}

// The 2D kernel is separable. Its RMS response to independent noise is
// sqrt(sum_ij (w_i w_j)^2) = sum_i w_i^2 for normalized 1D weights.
fn discrete_rms(half: &[f64]) -> f64 {
    let norm = 2. * half.iter().sum::<f64>() - 1.;
    (2. * half.iter().map(|w| w * w).sum::<f64>() - 1.) / norm.powi(2)
}

// Gaussian dye diffusion gives normalized autocorrelation exp(-u²/4σ²).
// Averaging over a square pixel of side p gives a 2D RMS ratio equal to
// the 1D variance ratio 2/p ∫₀ᵖ (1-u/p) exp(-u²/4σ²) du.
// Integrate in units of 2σ, truncating beyond exp(-36). The common 4σ
// cancels between pitches, including the limit of zero spread.
fn aperture_response(cloud_um: f64, edge: usize) -> f64 {
    let pitch = GATE_UM / edge as f64;
    let scale = 2. * cloud_um / pitch;
    let end = (1. / scale).min(6.);
    let step = end / 128.;
    let integral: f64 = (0..128)
        .map(|i| {
            let t = (i as f64 + 0.5) * step;
            (1. - scale * t) * (-t * t).exp()
        })
        .sum();
    integral * step / pitch
}

pub fn grain_gain(cloud_um: f64, edge: usize, weights: &[f64]) -> f32 {
    if edge == REFERENCE_EDGE {
        return 1.;
    }
    let reference = kernel(cloud_um, REFERENCE_EDGE);
    let relative_aperture =
        aperture_response(cloud_um, edge) / aperture_response(cloud_um, REFERENCE_EDGE);
    (relative_aperture * discrete_rms(&reference) / discrete_rms(weights)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    // Use a strip of uniform film to measure the complete pre-AgX scan.
    // Compare variances after averaging the reference residual in 2D.
    fn flat_field(width: usize) -> Vec<f64> {
        let model = crate::model::Model {
            sites: 512,
            subcells: 4,
            seed: 0,
            cloud_um: 20.,
        };
        let pixels = vec![[0.18; 3]; width * (width / 32)];
        model
            .scan(&pixels, width as u32, 0.)
            .into_iter()
            .map(|scan| {
                let residual = std::array::from_fn(|c| scan.grains[c] - scan.mean_scan[c]);
                f64::from(raw_core::color::matrices::M_REC2020_TO_XYZ_D65.mul_vec(residual)[1])
            })
            .collect()
    }

    fn box_rms(field: &[f64], width: usize, factor: usize) -> f64 {
        let mut energy = 0.;
        let mut count = 0;
        for rows in field
            .chunks_exact(width * factor)
            .skip(1)
            .take(field.len() / (width * factor) - 2)
        {
            for x in (factor..width - factor).step_by(factor) {
                let sum: f64 = rows
                    .chunks_exact(width)
                    .map(|row| row[x..x + factor].iter().sum::<f64>())
                    .sum();
                energy += (sum / (factor * factor) as f64).powi(2);
                count += 1;
            }
        }
        (energy / count as f64).sqrt()
    }

    #[test]
    fn flat_scan_tracks_reduced_reference_at_multiple_sizes() {
        let reference = flat_field(REFERENCE_EDGE);
        for factor in [2, 4] {
            let edge = REFERENCE_EDGE / factor;
            let preview = box_rms(&flat_field(edge), edge, 1);
            let reduced = box_rms(&reference, REFERENCE_EDGE, factor);
            let ratio = preview / reduced;
            eprintln!("flat {edge}px: {ratio:.4} × reduced reference RMS");
            assert!((ratio - 1.).abs() < 0.08);
        }
    }

    #[test]
    fn reference_is_identity_and_uncorrelated_noise_scales_with_pitch() {
        for spread in [0., 0.001, 20., 50.] {
            assert_eq!(
                grain_gain(spread, REFERENCE_EDGE, &kernel(spread, REFERENCE_EDGE)),
                1.
            );
        }
        for edge in [1, 512, 1024, 4096, 12000] {
            assert_eq!(
                grain_gain(0., edge, &[1.]),
                edge as f32 / REFERENCE_EDGE as f32
            );
        }
    }

    #[test]
    fn preview_rms_matches_explicit_reference_box_filter() {
        let reference = kernel(20., REFERENCE_EDGE);
        let norm = 2. * reference.iter().sum::<f64>() - 1.;
        for factor in [2, 4, 8, 16] {
            // Convolve the actual reference kernel with a uniform box.
            let mut box_weights = vec![0.; 2 * reference.len() + factor - 2];
            for shift in 0..factor {
                for i in 0..2 * reference.len() - 1 {
                    box_weights[shift + i] +=
                        reference[i.abs_diff(reference.len() - 1)] / (norm * factor as f64);
                }
            }
            let target = box_weights.iter().map(|v| v * v).sum::<f64>();
            let edge = REFERENCE_EDGE / factor;
            let weights = kernel(20., edge);
            let predicted = grain_gain(20., edge, &weights) as f64 * discrete_rms(&weights);
            assert!(
                (predicted / target - 1.).abs() < 0.05,
                "factor {factor}: {predicted} vs {target}"
            );
        }
    }
}
