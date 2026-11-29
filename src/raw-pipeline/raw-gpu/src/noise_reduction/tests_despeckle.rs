//! GPU parity for the half-res chroma despeckle clamp (#6018): images whose
//! specks carry far more detail than any neighbour, and a one-pixel line
//! whose strength varies along it so neighbour support binds, at amounts on
//! the ramp, at the default and past it, so the clamp provably fires.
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

/// A coloured column whose strength changes every row: each line pixel is
/// supported by its neighbours along the line, but only up to the
/// second-strongest of them, so the clamp moves the stronger pixels to that
/// neighbour's detail rather than to the margin.
fn lined(w: usize, h: usize) -> Vec<f32> {
    (0..w * h)
        .flat_map(|i| {
            let k = ((i / w * 7) % 5) as f32 / 4.0;
            let p = if i % w == 21 {
                [0.18 + 0.12 * k, 0.17 - 0.06 * k, 0.19 - 0.05 * k]
            } else {
                [0.18, 0.17, 0.19]
            };
            [p[0], p[1], p[2], 1.0]
        })
        .collect()
}

#[test]
fn gpu_keeps_a_supported_line_like_the_cpu_across_the_ramp() {
    let ctx = GpuContext::new_blocking().expect("GPU required");
    let (w, h) = (44usize, 38usize);
    let input = lined(w, h);
    for amount in [10.0_f32, 25.0, 50.0] {
        let reference = cpu(&input, w, h, true, amount);
        let (moved, _) = max_diff_at(&reference, &cpu(&input, w, h, false, amount));
        assert!(
            moved > 1e-3,
            "amount={amount}: the clamp moved the line by only {moved:e}"
        );
        let (error, at) = max_diff_at(&reference, &gpu(&ctx, &input, w, h, amount));
        assert!(
            error < 1e-4,
            "amount={amount}: GPU vs CPU {error:e} at pixel {}",
            at / 4
        );
    }
}

/// Odd dimensions put partial blocks on the right and bottom edges, and
/// specks on the corners and edges have only the neighbours inside the frame
/// as support; tied neighbours exercise the order statistics.
#[test]
fn gpu_despeckles_border_specks_on_an_odd_frame_like_the_cpu() {
    let ctx = GpuContext::new_blocking().expect("GPU required");
    let (w, h) = (45usize, 37usize);
    let border = [
        (0, 0),
        (w - 1, 0),
        (0, h - 1),
        (w - 1, h - 1),
        (0, 18),
        (22, h - 1),
    ];
    let input: Vec<f32> = (0..w * h)
        .flat_map(|i| {
            let p = if border.contains(&(i % w, i / w)) {
                [0.05, 0.004, 0.07]
            } else {
                [0.18, 0.17, 0.19]
            };
            [p[0], p[1], p[2], 1.0]
        })
        .collect();
    for amount in [10.0_f32, 25.0, 50.0] {
        let reference = cpu(&input, w, h, true, amount);
        let (moved, _) = max_diff_at(&reference, &cpu(&input, w, h, false, amount));
        assert!(
            moved > 1e-2,
            "amount={amount}: the clamp moved the border specks by only {moved:e}"
        );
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

/// #6246: a buffer whose top-left is odd in the developed frame (an oriented
/// odd-length axis or a cut-out) runs the CPU window's 2×2 grid, not one
/// anchored at the buffer.
#[test]
fn gpu_runs_an_odd_origin_grid_like_the_cpu_window() {
    let ctx = GpuContext::new_blocking().expect("GPU required");
    let (w, h) = (45usize, 37usize);
    let input = speckled(w, h, [0.05, 0.004, 0.07]);
    let window = |origin: (i32, i32)| {
        let mut img = Image::new(w as u32, h as u32, ColorSpace::SceneLinearRec2020);
        img.pixels = input.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
        noise_reduction::apply_color_window_cancellable(
            &mut img,
            25.0,
            raw_core::cancel::CancelToken::never(),
            None,
            100,
            1.0,
            origin,
        );
        img.pixels
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 1.0])
            .collect::<Vec<f32>>()
    };
    for origin in [[1, 0], [0, 1], [1, 1], [-3, 4]] {
        let reference = window((origin[0], origin[1]));
        let (moved, _) = max_diff_at(&reference, &window((0, 0)));
        let expect_moved = origin.iter().any(|o| o.rem_euclid(2) == 1);
        assert_eq!(
            moved > 1e-3,
            expect_moved,
            "{origin:?}: grid moved {moved:e}"
        );
        let img = GpuImage::upload(&ctx, &input, w as u32, h as u32);
        let pass = NlmColorPass {
            grid_origin: origin,
            ..color_pass(25.0)
        };
        let out = ChainRunner::new(&ctx, &img).run_blocking(&[&pass]);
        let (error, at) = max_diff_at(&reference, &out);
        assert!(
            error < 1e-4,
            "{origin:?}: GPU vs CPU {error:e} at pixel {}",
            at / 4
        );
    }
}
