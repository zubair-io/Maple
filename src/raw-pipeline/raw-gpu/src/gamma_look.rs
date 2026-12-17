//! The live chain's sRGB gamma, Auto Profile and Richness in one pass (#6242, #6612).
//!
//! For a RAW shape with fitted Auto artifacts the live chain runs sRGB gamma,
//! the Auto Profile curve and the residual LUT back to back, all per-pixel.
//! [`GammaLookPass`] runs them in one dispatch, so the image crosses memory
//! once instead of three times. Each stage is the WGSL function its standalone
//! pass runs, and the output is byte-identical to those passes in sequence
//! (`gamma_look/tests.rs`). Display encode and the P3 Auto split / restore stay
//! separate passes: their gamut compression does not compile to the same bits
//! inside a larger kernel. The canonical composer (`build_split`) keeps the
//! standalone passes.

use crate::auto_profile_curve::{
    curve_meta_flags, profile_curve_is_active, PROFILE_CURVE_FLAT_LEN,
};
use crate::chain::Pass;
use crate::context::GpuContext;
use crate::full_chain::{FullChainInputs, InputShape};
use crate::residual_lut::{residual_lut_flat_len, residual_lut_is_active};
use crate::spatial::{encode_simple, pool_data_storage};
use std::borrow::Cow;

const COLOR_MATRICES: &str = include_str!("generated/color_matrices.wgsl");
const AUTO_PROFILE_CURVE_LIB: &str = include_str!("auto_profile_curve_lib.wgsl");
const RESIDUAL_LUT_LIB: &str = include_str!("residual_lut_lib.wgsl");

/// WGSL has no `#include`: the modules each look pipeline compiles, assembled
/// the way `src/scripts/check_wgsl.sh` validates them.
pub(crate) fn auto_profile_curve_module() -> String {
    [
        COLOR_MATRICES,
        include_str!("display_gamut_lib.wgsl"),
        AUTO_PROFILE_CURVE_LIB,
        include_str!("auto_profile_curve.wgsl"),
    ]
    .join("\n")
}

pub(crate) fn residual_lut_module() -> String {
    [RESIDUAL_LUT_LIB, include_str!("residual_lut.wgsl")].join("\n")
}

fn gamma_look_module() -> String {
    [
        COLOR_MATRICES,
        include_str!("display_gamut_lib.wgsl"),
        AUTO_PROFILE_CURVE_LIB,
        RESIDUAL_LUT_LIB,
        include_str!("gamma_look.wgsl"),
    ]
    .join("\n")
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    count: u32,
    curve_active: u32,
    curve_identity: u32,
    curve_apply_chroma: u32,
    lut_size: u32,
    opaque_zero: u32,
    richness: f32,
    _pad1: u32,
}

impl FullChainInputs<'_> {
    pub(crate) fn richness_is_active(&self) -> bool {
        self.richness.is_finite() && self.richness != 0.0
    }
}

/// sRGB gamma → (Auto curve) → (residual LUT) → (Richness) in one dispatch.
/// Only RAWs with fitted artifacts take the Auto stages.
pub(crate) struct GammaLookPass<'a> {
    richness: f32,
    curve: Option<Cow<'a, [f32]>>,
    lut: Option<(usize, Cow<'a, [f32]>)>,
}

impl<'a> GammaLookPass<'a> {
    /// With no look and zero Richness, keep the plain sRGB gamma pass.
    pub(crate) fn new(inputs: &'a FullChainInputs<'_>) -> Option<Self> {
        let is_raw_shape = inputs.input_shape == InputShape::PostDcpRec2020Fp16;
        let curve = (is_raw_shape && profile_curve_is_active(&inputs.profile_curve_flat))
            .then(|| inputs.profile_curve_flat.as_ref().into());
        let lut = (is_raw_shape
            && residual_lut_is_active(inputs.residual_lut_size, &inputs.residual_lut_data))
        .then(|| {
            (
                inputs.residual_lut_size,
                inputs.residual_lut_data.as_ref().into(),
            )
        });
        let richness = if inputs.richness_is_active() {
            inputs.richness
        } else {
            0.0
        };
        (curve.is_some() || lut.is_some() || richness != 0.0).then_some(Self {
            richness,
            curve,
            lut,
        })
    }
}

impl GpuContext {
    fn gamma_look_pipeline(&self) -> &wgpu::ComputePipeline {
        self.gamma_look_pipeline.get_or_init(|| {
            crate::context_pipelines_helpers::compile_source(
                &self.device,
                "gamma-look",
                &gamma_look_module(),
            )
        })
    }
}

impl Pass for GammaLookPass<'_> {
    fn encode(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::Buffer,
        dst: &wgpu::Buffer,
        dims: (u32, u32),
    ) {
        let pixel_count = dims.0 * dims.1;
        let absent = [0.0f32];
        let (curve, (curve_identity, curve_apply_chroma)) = match &self.curve {
            Some(flat) => {
                assert_eq!(
                    flat.len(),
                    PROFILE_CURVE_FLAT_LEN,
                    "auto-profile curve flat length must be {PROFILE_CURVE_FLAT_LEN}"
                );
                (flat.as_ref(), curve_meta_flags(flat))
            }
            None => (&absent[..], (0, 0)),
        };
        let (lut_size, lut) = match &self.lut {
            Some((size, data)) => {
                assert!(*size >= 2, "residual LUT size must be >= 2, got {size}");
                assert_eq!(
                    data.len(),
                    residual_lut_flat_len(*size),
                    "residual LUT flat length must be size^3 * 3 = {}",
                    residual_lut_flat_len(*size)
                );
                (*size as u32, data.as_ref())
            }
            None => (0, &absent[..]),
        };
        let params = Params {
            count: pixel_count,
            curve_active: u32::from(self.curve.is_some()),
            curve_identity,
            curve_apply_chroma,
            lut_size,
            opaque_zero: 0,
            richness: self.richness,
            _pad1: 0,
        };
        let curve_buf = pool_data_storage(ctx, bytemuck::cast_slice(curve), "gamma-look-curve");
        let lut_buf = pool_data_storage(ctx, bytemuck::cast_slice(lut), "gamma-look-lut");
        encode_simple(
            ctx,
            encoder,
            ctx.gamma_look_pipeline(),
            bytemuck::bytes_of(&params),
            &[src, dst, curve_buf.as_ref(), lut_buf.as_ref()],
            pixel_count,
            "gamma-look",
        );
    }
}

/// Canonical composer only. The live composer applies the same WGSL function
/// in gamma_look, so dragging Richness adds no extra full-frame dispatch.
pub(crate) struct RichnessPass(pub(crate) f32);

impl Pass for RichnessPass {
    fn encode(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::Buffer,
        dst: &wgpu::Buffer,
        dims: (u32, u32),
    ) {
        let pipeline = ctx.richness_pipeline.get_or_init(|| {
            crate::context_pipelines_helpers::compile_source_entry(
                &ctx.device,
                "richness",
                &gamma_look_module(),
                "main_richness",
            )
        });
        let params = Params {
            count: dims.0 * dims.1,
            richness: self.0,
            ..bytemuck::Zeroable::zeroed()
        };
        encode_simple(
            ctx,
            encoder,
            pipeline,
            bytemuck::bytes_of(&params),
            &[src, dst],
            params.count,
            "richness",
        );
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gamma_look/tests.rs"]
mod tests;
