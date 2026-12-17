//! Signed Invert + Color blend on the final, encoded sRGB render (#6612).
//! The P3 encoder runs this on its sRGB proxy before restoring wide-gamut chroma.
use crate::image::{ColorSpace, Image};
use rayon::prelude::*;

/// Both endpoints of the −100…100 slider represent a 30% blend.
pub const MAX_BLEND: f32 = 0.30;
/// Nonseparable Color blend-mode weights, applied in encoded RGB.
pub const LUMA: [f32; 3] = [0.30, 0.59, 0.11];

#[inline]
pub(crate) fn active(richness: f32) -> bool {
    richness.is_finite() && richness != 0.0
}

/// Negative moves toward the luma-matched complement. Positive moves away
/// from it along the same line, with a smooth shoulder at the gamut boundary.
#[inline]
pub fn apply_pixel(rgb: [f32; 3], richness: f32) -> [f32; 3] {
    if !active(richness) {
        return rgb;
    }
    let rgb = super::encode::guard_pixel(rgb);
    let [r, g, b] = rgb;
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    let l = LUMA[0] * r + LUMA[1] * g + LUMA[2] * b;
    if hi <= l || lo >= l {
        return rgb;
    }
    // SetLum(1 - rgb, l) = 2*l - rgb. ClipColor scales the complementary
    // vector toward l until it fits in the cube, keeping all channels linked.
    let k = if 2.0 * l < hi {
        l / (hi - l)
    } else if 2.0 * l - lo > 1.0 {
        (1.0 - l) / (l - lo)
    } else {
        1.0
    };
    let gain = richness.clamp(-100.0, 100.0) * (MAX_BLEND / 100.0) * (1.0 + k);
    let gain = if gain > 0.0 {
        let headroom = ((1.0 - hi) / (hi - l)).min(lo / (l - lo)).max(0.0);
        if gain > 0.5 * headroom {
            headroom * (1.0 - headroom / (4.0 * gain))
        } else {
            gain
        }
    } else {
        gain
    };
    rgb.map(|c| c + (c - l) * gain)
}

/// The zero path skips the entire image traversal.
pub fn apply(image: &mut Image, richness: f32) {
    if active(richness) {
        image.assert_space(ColorSpace::DisplayEncodedSrgb);
        image
            .pixels
            .par_iter_mut()
            .for_each(|p| *p = apply_pixel(*p, richness));
    }
}

/// Encode a display-linear raster with no Auto artifacts.
pub(crate) fn encode(image: &mut Image, target: super::encode::TargetPrimaries, richness: f32) {
    use super::encode;
    if target == encode::TargetPrimaries::P3 && active(richness) {
        encode::rec2020_to_p3_auto_encoded(image, |p| apply_pixel(p, richness));
    } else {
        encode::rec2020_to_display(image, target);
        encode::srgb_gamma_encode(image);
        apply(image, richness);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(actual: [f32; 3], expected: [f32; 3]) {
        for (a, e) in actual.into_iter().zip(expected) {
            assert!((a - e).abs() < 2e-6, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn signed_thirty_percent_endpoints_and_reference_five_percent() {
        let rgb = [0.55, 0.45, 0.40];
        near(apply_pixel(rgb, -100.0), [0.5047, 0.4647, 0.4447]);
        near(apply_pixel(rgb, 100.0), [0.5953, 0.4353, 0.3553]);
        near(apply_pixel(rgb, -50.0 / 3.0), [0.54245, 0.45245, 0.40745]);
        assert_eq!(apply_pixel(rgb, 120.0), apply_pixel(rgb, 100.0));
        assert_eq!(apply_pixel(rgb, -120.0), apply_pixel(rgb, -100.0));
        // Inverting red would produce a cyan outside this luma's gamut.
        let red = [1.0, 0.0, 0.0];
        near(apply_pixel(red, -100.0), [0.7, 0.12857143, 0.12857143]);
        assert_eq!(apply_pixel(red, 100.0), red);
        near(
            apply_pixel([0.0, 1.0, 1.0], -100.0),
            [0.3, 0.87142855, 0.87142855],
        );
    }

    #[test]
    fn bypass_is_bit_exact_even_before_gamut_guard() {
        let rgb = [1.2, -0.0, -0.02];
        for v in [0.0, -0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(apply_pixel(rgb, v).map(f32::to_bits), rgb.map(f32::to_bits));
        }
        for v in [-100.0, -1.0, 0.0, 1.0, 100.0] {
            for i in 0..=255 {
                let gray = [i as f32 / 255.0; 3];
                assert_eq!(apply_pixel(gray, v), gray);
            }
        }
    }

    #[test]
    fn rgb_grid_preserves_luma_and_channel_order_with_monotonic_spread() {
        let luma = |[r, g, b]: [f32; 3]| 0.30 * r + 0.59 * g + 0.11 * b;
        for n in 0..33usize.pow(3) {
            let rgb = [n % 33, (n / 33) % 33, n / (33 * 33)].map(|v| v as f32 / 32.0);
            let mut last = [0.0; 3];
            for v in [-100.0, -50.0, -1.0, 0.0, 1.0, 50.0, 100.0] {
                let out = apply_pixel(rgb, v);
                assert!(
                    out.iter().all(|c| (0.0..=1.0).contains(c)),
                    "{rgb:?} {v} {out:?}"
                );
                assert!((luma(out) - luma(rgb)).abs() < 3e-7);
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    assert!((out[i] - out[j]) * (rgb[i] - rgb[j]) >= 0.0);
                    let spread = (out[i] - out[j]).abs();
                    assert!(spread + 2e-7 >= last[i]);
                    last[i] = spread;
                }
            }
        }
    }
}
