//! GPU parity for the half-res chroma despeckle clamp (#6018): images whose
//! specks sit far outside their neighbourhood's range, at amounts on the
//! ramp, at the default and past it, so the clamp provably fires.
use super::tests::{color_pass, max_diff_at};
use super::*;
use crate::{chain::ChainRunner, image::GpuImage};
use raw_core::{
    image::{ColorSpace, Image},
    stages::noise_reduction,
};

const SPECKS: [(usize, usize); 3] = [(23, 17), (30, 26), (8, 33)];

fn speckled(w: usize, h: usize, speck: [f32; 3]) -> Vec<f32> {
    (0..w * h)
        .flat_map(|i| {
            let p = if SPECKS.contains(&(i % w, i / w)) {
                speck
            } else {
                [0.18, 0.17, 0.19]
            };
            [p[0], p[1], p[2], 1.0]
        })
        .collect()
}

fn cpu(input: &[f32], w: usize, h: usize, despeckle: bool, amount: f32) -> Vec<f32> {
    let mut img = Image::new(w as u32, h as u32, ColorSpace::SceneLinearRec2020);
    img.pixels = input.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
    if despeckle {
        noise_reduction::apply_color(&mut img, amount, None, 100);
    } else {
        noise_reduction::apply_color_without_despeckle(&mut img, amount, None, 100);
    }
    img.pixels
        .iter()
        .flat_map(|p| [p[0], p[1], p[2], 1.0])
        .collect()
}

fn gpu(ctx: &GpuContext, input: &[f32], w: usize, h: usize, amount: f32) -> Vec<f32> {
    let img = GpuImage::upload(ctx, input, w as u32, h as u32);
    ChainRunner::new(ctx, &img).run_blocking(&[&color_pass(amount)])
}

#[test]
fn gpu_despeckles_a_hot_pixel_like_the_cpu_across_the_ramp() {
    let ctx = GpuContext::new_blocking().expect("GPU required");
    let (w, h) = (48usize, 40usize);
    let input = speckled(w, h, [0.05, 0.004, 0.07]);
    for amount in [10.0_f32, 25.0, 50.0] {
        let reference = cpu(&input, w, h, true, amount);
        let (moved, _) = max_diff_at(&reference, &cpu(&input, w, h, false, amount));
        assert!(
            moved > 1e-2,
            "amount={amount}: the clamp moved the specks by only {moved:e}"
        );
        let (error, at) = max_diff_at(&reference, &gpu(&ctx, &input, w, h, amount));
        assert!(
            error < 1e-4,
            "amount={amount}: GPU vs CPU {error:e} at pixel {}",
            at / 4
        );
    }
}

/// A one-pixel colour line, a diagonal and a two-pixel dash: the neighbour
/// support test keeps the first two and clamps the dash's ends on the CPU,
/// and the GPU must make the same call pixel for pixel.
#[test]
fn gpu_keeps_thin_colour_lines_like_the_cpu() {
    let ctx = GpuContext::new_blocking().expect("GPU required");
    let (w, h) = (48usize, 40usize);
    let line = [0.05_f32, 0.004, 0.07];
    let on_line =
        |c: usize, r: usize| c == 13 || c + 4 == r + 20 || (r == 30 && (36..38).contains(&c));
    let input: Vec<f32> = (0..w * h)
        .flat_map(|i| {
            let p = if on_line(i % w, i / w) {
                line
            } else {
                [0.18, 0.17, 0.19]
            };
            [p[0], p[1], p[2], 1.0]
        })
        .collect();
    for amount in [10.0_f32, 25.0, 50.0] {
        let reference = cpu(&input, w, h, true, amount);
        let (error, at) = max_diff_at(&reference, &gpu(&ctx, &input, w, h, amount));
        assert!(
            error < 1e-4,
            "amount={amount}: GPU vs CPU {error:e} at pixel {}",
            at / 4
        );
    }
}

/// A NaN or infinite pixel must not trip the clamp on either side. The GPU
/// filter's running sums carry a non-finite sample further than the CPU's
/// (about 2× the poisoned area, with or without the clamp), so the gate
/// checks what both can promise: every pixel the CPU leaves non-finite is
/// non-finite on the GPU too (an inverted clamp range would instead write a
/// huge finite value), and wherever both are finite they agree.
#[test]
fn gpu_leaves_a_non_finite_neighbourhood_like_the_cpu() {
    let ctx = GpuContext::new_blocking().expect("GPU required");
    let (w, h) = (40usize, 40usize);
    for bad in [f32::NAN, f32::INFINITY] {
        let input = speckled(w, h, [bad, 0.17, 0.19]);
        let reference = cpu(&input, w, h, true, 25.0);
        let out = gpu(&ctx, &input, w, h, 25.0);
        let mut both_finite = 0usize;
        for (i, (c, g)) in reference.iter().zip(&out).enumerate() {
            match (c.is_finite(), g.is_finite()) {
                (true, true) => {
                    both_finite += 1;
                    assert!((c - g).abs() < 1e-4, "{bad}: index {i}: {c} vs {g}");
                }
                (false, true) => panic!("{bad}: index {i}: CPU non-finite, GPU wrote {g}"),
                _ => {}
            }
        }
        assert!(
            both_finite > reference.len() / 2,
            "{bad}: too little left to compare"
        );
    }
}

/// A sensor-order upload of an odd-sized frame carries its EXIF tag, and the
/// GPU filter must use the upright frame's 2×2 grid exactly as the CPU does
/// through `upright_grid_origin`.
#[test]
fn gpu_anchors_the_grid_to_the_upright_frame_in_every_orientation() {
    let ctx = GpuContext::new_blocking().expect("GPU required");
    let (w, h) = (47usize, 39usize);
    let input = speckled(w, h, [0.05, 0.004, 0.07]);
    for tag in 1..=8u16 {
        let orientation = raw_core::image::ExifOrientation::from_u16(tag);
        let mut img = Image::new(w as u32, h as u32, ColorSpace::SceneLinearRec2020);
        img.pixels = input.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
        noise_reduction::apply_color_window_cancellable(
            &mut img,
            25.0,
            raw_core::CancelToken::never(),
            None,
            100,
            1.0,
            noise_reduction::upright_grid_origin(orientation, (w as u32, h as u32), (0, 0)),
        );
        let reference: Vec<f32> = img
            .pixels
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 1.0])
            .collect();
        let upload = GpuImage::upload(&ctx, &input, w as u32, h as u32);
        let pass = NlmColorPass {
            orientation: u32::from(tag),
            ..color_pass(25.0)
        };
        let out = ChainRunner::new(&ctx, &upload).run_blocking(&[&pass]);
        let (error, at) = max_diff_at(&reference, &out);
        assert!(
            error < 1e-4,
            "orientation {tag}: GPU vs CPU {error:e} at pixel {}",
            at / 4
        );
    }
}

#[test]
fn the_grid_offset_mirrors_raw_core_for_every_tag() {
    for tag in 0..=9u32 {
        for (w, h) in [(6u32, 4u32), (7, 4), (6, 5), (7, 5)] {
            let orientation = raw_core::image::ExifOrientation::from_u16(tag as u16);
            let (x, y) = noise_reduction::upright_grid_origin(orientation, (w, h), (0, 0));
            assert_eq!(
                super::half_grid::upright_grid_offset(tag, w, h),
                (x.rem_euclid(2) as u32, y.rem_euclid(2) as u32),
                "tag {tag} at {w}x{h}"
            );
        }
    }
}
