//! Richness runs after gamma and Auto for all input shapes, in the sRGB
//! part of the view tail even on Display P3.

use super::tests::{neutral_case, LIVE_CHAIN_BUDGET, TEST_SESSION_ID};
use super::*;
use crate::full_chain::oracle::{
    frame_whites_anchor, max_abs_diff, nonidentity_lut, scene_linear_rgba,
};
use crate::{ChainRunner, GpuContext, GpuImage, Pass};
use raw_core::image::{ColorSpace, Image};
use raw_core::view::encode::TargetPrimaries;

fn agx_output(input: &[f32]) -> Vec<f32> {
    let mut display = Image::new(8, 8, ColorSpace::SceneLinearRec2020);
    display.whites_anchor_ev = Some(frame_whites_anchor(input));
    for (px, src) in display.pixels.iter_mut().zip(input.chunks_exact(4)) {
        *px = [src[0], src[1], src[2]];
    }
    raw_core::view::agx::apply(&mut display, 0.0, 0.0);
    display
        .pixels
        .iter()
        .flat_map(|p| [p[0], p[1], p[2], 1.0])
        .collect()
}

#[test]
fn richness_changes_the_pool_signature_only_when_binding_layout_changes() {
    let case = neutral_case();
    for target_primaries in [0, 1] {
        for shape in [
            InputShape::PostDcpRec2020Fp16,
            InputShape::LinearRec2020Fp16,
            InputShape::SrgbGammaEncoded8,
        ] {
            let mut inputs = case.gpu_inputs();
            inputs.input_shape = shape;
            inputs.target_primaries = target_primaries;
            let signature = |inputs: &FullChainInputs| {
                assert_eq!(
                    view_tail_pass_count(inputs),
                    build_live_chain(inputs, AirlightSource::OnGpu).len()
                );
                chain_signature(inputs, (8, 8), TEST_SESSION_ID)
            };
            let plain = signature(&inputs);
            inputs.richness = f32::NAN;
            assert_eq!(signature(&inputs), plain);
            inputs.richness = -100.0;
            let active = signature(&inputs);
            // Only Auto RAW already needs the fused pass with these artifacts.
            assert_eq!(active == plain, shape == InputShape::PostDcpRec2020Fp16);
            inputs.richness = 100.0;
            assert_eq!(active, signature(&inputs));
        }
    }
}

#[test]
fn richness_matches_cpu_on_auto_neutral_and_non_raw_shapes() {
    let input = scene_linear_rgba(8, 8);
    let raw = agx_output(&input);
    let ctx = GpuContext::new_blocking().expect("gpu context");
    let image = GpuImage::upload(&ctx, &input, 8, 8);
    let runner = ChainRunner::new(&ctx, &image);
    let case = neutral_case();
    let lut = nonidentity_lut(9);
    for (shape, auto) in [
        (InputShape::PostDcpRec2020Fp16, true),
        (InputShape::PostDcpRec2020Fp16, false),
        (InputShape::LinearRec2020Fp16, false),
        (InputShape::SrgbGammaEncoded8, false),
    ] {
        let mut inputs = case.gpu_inputs_for(&input);
        inputs.input_shape = shape;
        let pre_encode = if shape == InputShape::PostDcpRec2020Fp16 {
            inputs.profile_curve_flat = Vec::new().into();
            inputs.residual_lut_size = if auto { lut.size } else { 0 };
            inputs.residual_lut_data = if auto { lut.data.clone() } else { Vec::new() }.into();
            &raw
        } else {
            // The supplied Auto artifacts must be ignored on non-RAW.
            &input
        };
        for target in [TargetPrimaries::Srgb, TargetPrimaries::P3] {
            inputs.target_primaries = u32::from(target == TargetPrimaries::P3);
            for richness in [-100.0, 100.0] {
                inputs.richness = richness;
                let passes = build_live_chain(&inputs, AirlightSource::OnGpu);
                let refs: Vec<&dyn Pass> = passes.iter().map(|p| p.as_ref()).collect();
                let gpu = runner.run_blocking(&refs);
                let cpu = if auto {
                    raw_core::pipeline::encode_display_auto_richness_f32(
                        pre_encode, 8, 8, target, lut.size, &lut.data, richness,
                    )
                } else {
                    raw_core::pipeline::encode_display_richness_f32(
                        pre_encode, 8, 8, target, richness,
                    )
                }
                .unwrap();
                assert!(gpu.iter().all(|v| v.is_finite()));
                let diff = max_abs_diff(&gpu, &cpu);
                eprintln!("{shape:?} Auto={auto} {target:?} Richness {richness}: max absolute error {diff:e}");
                assert!(diff < LIVE_CHAIN_BUDGET);
            }
        }
    }
}
