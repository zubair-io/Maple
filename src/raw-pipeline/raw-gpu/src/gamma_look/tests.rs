//! The fused sRGB gamma + look pass (#6242) is byte-identical to the standalone
//! passes it replaces, run in sequence through the same ping-pong chain, behind
//! every display encode head and for every combination of Auto curve and
//! residual LUT.

use super::*;
use crate::auto_profile_curve::AutoProfileCurvePass;
use crate::chain::ChainRunner;
use crate::display_encode::DisplayEncodePass;
use crate::full_chain::oracle::{
    identity_lut, nonidentity_curve, nonidentity_lut, scene_linear_rgba,
};
use crate::image::GpuImage;
use crate::p3_auto::{p3_auto_passes, HeadroomPlane};
use crate::residual_lut::ResidualLutPass;
use crate::srgb_gamma::SrgbGammaPass;
use raw_core::view::auto_profile::curve::ProfileCurve;

const WIDTH: usize = 97;
const HEIGHT: usize = 61;

/// Structured scene data plus a hash-driven spread over negatives, deep
/// shadows, the gamma knee, saturated and out-of-gamut colour, HDR highlights
/// and non-finite lanes, with alpha varied so its pass-through is checked.
fn tail_input() -> Vec<f32> {
    let structured = scene_linear_rgba(WIDTH, HEIGHT / 2);
    let spread = (0..WIDTH * (HEIGHT - HEIGHT / 2)).flat_map(|i| {
        let hash = |k: u32| {
            let x = (i as u32).wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B);
            let x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
            (x ^ (x >> 12)) as f32 / u32::MAX as f32
        };
        let lane = |k: u32| match i % 17 {
            0 => -0.2 * hash(k),
            1 => 0.004 * hash(k),
            2 => 8.0 + 40.0 * hash(k),
            3 if k == 1 => f32::NAN,
            4 if k == 2 => f32::INFINITY,
            _ => 1.6 * hash(k) * hash(k + 7),
        };
        [lane(0), lane(1), lane(2), hash(3)]
    });
    structured.into_iter().chain(spread).collect()
}

/// The shape the Auto fit ships when it emits a curve: per-channel curves,
/// identity matrix, no Oklab correction.
fn production_curve() -> Vec<f32> {
    ProfileCurve {
        matrix: ProfileCurve::identity().matrix,
        ..nonidentity_curve()
    }
    .to_flat()
}

fn chroma_curve() -> Vec<f32> {
    ProfileCurve {
        chroma_boost: 1.08,
        chroma_offset: [0.004, -0.003],
        lightness_offset: 0.01,
        lightness_band_offsets: [0.0, 0.01, -0.02, 0.015, 0.0],
        ab_band_offsets: [
            [0.0, 0.0],
            [0.003, -0.002],
            [0.0, 0.004],
            [-0.003, 0.0],
            [0.0, 0.0],
        ],
        ..nonidentity_curve()
    }
    .to_flat()
}

fn run(ctx: &GpuContext, input: &[f32], passes: &[&dyn Pass]) -> Vec<u32> {
    let image = GpuImage::upload(ctx, input, WIDTH as u32, HEIGHT as u32);
    ChainRunner::new(ctx, &image)
        .run_blocking(passes)
        .iter()
        .map(|v| v.to_bits())
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum Head {
    Srgb,
    DisplayP3,
    P3Auto,
}

#[test]
fn fused_gamma_look_is_byte_identical_to_the_separate_passes() {
    let ctx = GpuContext::new_blocking().expect("gpu context");
    let input = tail_input();
    let curves: [(&str, Option<Vec<f32>>); 5] = [
        ("absent", None),
        ("identity", Some(ProfileCurve::identity().to_flat())),
        ("production", Some(production_curve())),
        ("matrix", Some(nonidentity_curve().to_flat())),
        ("chroma", Some(chroma_curve())),
    ];
    let branch_flags: Vec<_> = curves
        .iter()
        .filter_map(|(_, curve)| curve.as_deref().map(curve_meta_flags))
        .collect();
    assert_eq!(
        branch_flags,
        [(1, 0), (1, 0), (0, 0), (0, 1)],
        "the curves must cover the identity-matrix, matrix and Oklab branches"
    );
    let luts: [(&str, Option<(usize, Vec<f32>)>); 4] = [
        ("absent", None),
        ("identity 33", Some((33, identity_lut(33).data))),
        ("warped 9", Some((9, nonidentity_lut(9).data))),
        ("warped 33", Some((33, nonidentity_lut(33).data))),
    ];
    for head in [Head::Srgb, Head::DisplayP3, Head::P3Auto] {
        for (curve_name, curve) in &curves {
            for (lut_name, lut) in &luts {
                let encode = DisplayEncodePass {
                    target_primaries: u32::from(matches!(head, Head::DisplayP3)),
                };
                let (split, restore) = p3_auto_passes(HeadroomPlane::default());
                let p3_auto = matches!(head, Head::P3Auto);
                let head_pass: &dyn Pass = if p3_auto { &split } else { &encode };
                let restore_pass = p3_auto.then_some(&restore as &dyn Pass);
                let curve_pass = curve.as_ref().map(|flat| AutoProfileCurvePass {
                    flat_curve: flat.as_slice().into(),
                });
                let lut_pass = lut.as_ref().map(|(size, data)| ResidualLutPass {
                    size: *size,
                    data: data.as_slice().into(),
                });
                let separate: Vec<&dyn Pass> = [Some(head_pass), Some(&SrgbGammaPass as &dyn Pass)]
                    .into_iter()
                    .chain([
                        curve_pass.as_ref().map(|p| p as &dyn Pass),
                        lut_pass.as_ref().map(|p| p as &dyn Pass),
                        restore_pass,
                    ])
                    .flatten()
                    .collect();
                let gamma_look = GammaLookPass {
                    richness: 0.0,
                    curve: curve.as_deref().map(Cow::Borrowed),
                    lut: lut
                        .as_ref()
                        .map(|(size, data)| (*size, Cow::Borrowed(data.as_slice()))),
                };
                let fused: Vec<&dyn Pass> = [
                    Some(head_pass),
                    Some(&gamma_look as &dyn Pass),
                    restore_pass,
                ]
                .into_iter()
                .flatten()
                .collect();
                let expected = run(&ctx, &input, &separate);
                let actual = run(&ctx, &input, &fused);
                let mismatches = expected.iter().zip(&actual).filter(|(a, b)| a != b).count();
                assert_eq!(
                    mismatches,
                    0,
                    "{head:?}, {curve_name} curve, {lut_name} LUT: {mismatches} of {} lanes differ",
                    expected.len()
                );
            }
        }
    }
}

/// The live builder's gates: the look stages only for a RAW shape with fitted
/// artifacts, and no fused pass at all when neither is engaged.
#[test]
fn gamma_look_follows_the_live_gates() {
    let case = crate::full_chain::oracle::Case {
        model: Default::default(),
        capture: None,
        curve: Some(nonidentity_curve()),
        lut: nonidentity_lut(9),
        wb_method: raw_core::types::WbMethod::Cat16,
        film_lut: None,
        film_strength: 0.0,
    };
    let raw = case.gpu_inputs();
    let pass = GammaLookPass::new(&raw).expect("fitted RAW engages the look");
    assert!(pass.curve.is_some() && pass.lut.is_some());

    let curve_only = FullChainInputs {
        residual_lut_size: 0,
        residual_lut_data: Vec::new().into(),
        ..case.gpu_inputs()
    };
    let pass = GammaLookPass::new(&curve_only).expect("a fitted curve engages the look");
    assert!(pass.curve.is_some() && pass.lut.is_none());

    let neutral = FullChainInputs {
        profile_curve_flat: Vec::new().into(),
        residual_lut_size: 0,
        residual_lut_data: Vec::new().into(),
        ..case.gpu_inputs()
    };
    assert!(GammaLookPass::new(&neutral).is_none());

    let non_raw = FullChainInputs {
        input_shape: InputShape::LinearRec2020Fp16,
        ..case.gpu_inputs()
    };
    assert!(GammaLookPass::new(&non_raw).is_none());
}

#[test]
fn richness_matches_encoded_cpu_on_greys_bounds_and_out_of_gamut_samples() {
    let ctx = GpuContext::new_blocking().expect("gpu context");
    let input: Vec<f32> = [
        [0.0, 0.0, 0.0, 0.1],
        [1.0, 1.0, 1.0, 0.2],
        [0.4, 0.4, 0.4, 0.3],
        [0.71, 0.35, 0.24, 0.4],
        [0.32, 0.52, 0.76, 0.5],
        [1.0, 0.0, 0.0, 0.6],
        [0.03, 0.04, 0.9, 0.7],
        [0.04, 0.98, 0.94, 0.8],
        [0.9, -0.2, 0.1, 0.9],
        [0.4, 1.07, 0.8, 1.0],
    ]
    .into_iter()
    .flatten()
    .collect();
    let image = GpuImage::upload(&ctx, &input, (input.len() / 4) as u32, 1);
    let runner = ChainRunner::new(&ctx, &image);
    for value in [-150.0, -100.0, -50.0, 0.0, 50.0, 100.0, 150.0] {
        let actual = runner.run_blocking(&[&RichnessPass(value)]);
        for (src, out) in input.chunks_exact(4).zip(actual.chunks_exact(4)) {
            assert_eq!(out[3].to_bits(), src[3].to_bits());
            if value == 0.0 || (src[0] == src[1] && src[1] == src[2]) {
                assert!(out.iter().zip(src).all(|(a, b)| a.to_bits() == b.to_bits()));
            }
            let cpu = raw_core::view::richness::apply_pixel([src[0], src[1], src[2]], value);
            let tolerance = if src[..3].iter().all(|v| (0.0..=1.0).contains(v)) {
                3e-6
            } else {
                1e-4
            };
            assert!(
                out.iter().zip(cpu).all(|(a, b)| (*a - b).abs() < tolerance),
                "Richness {value} on {src:?}: GPU {out:?}, CPU {cpu:?}"
            );
        }
    }
}

#[test]
fn richness_fused_after_auto_matches_the_standalone_chain() {
    let ctx = GpuContext::new_blocking().expect("gpu context");
    let input = scene_linear_rgba(WIDTH, HEIGHT);
    let curve = production_curve();
    let lut = nonidentity_lut(9);
    let encode = DisplayEncodePass {
        target_primaries: 0,
    };
    let standalone_curve = AutoProfileCurvePass {
        flat_curve: curve.as_slice().into(),
    };
    let standalone_lut = ResidualLutPass {
        size: lut.size,
        data: lut.data.as_slice().into(),
    };
    for richness in [-100.0, 100.0] {
        let fused = GammaLookPass {
            curve: Some(curve.as_slice().into()),
            lut: Some((lut.size, lut.data.as_slice().into())),
            richness,
        };
        let actual = run(&ctx, &input, &[&encode, &fused]);
        let expected = run(
            &ctx,
            &input,
            &[
                &encode,
                &SrgbGammaPass,
                &standalone_curve,
                &standalone_lut,
                &RichnessPass(richness),
            ],
        );
        let mismatches = expected.iter().zip(&actual).filter(|(a, b)| a != b).count();
        assert_eq!(mismatches, 0, "Richness {richness}: differing fused lanes");
    }
}
