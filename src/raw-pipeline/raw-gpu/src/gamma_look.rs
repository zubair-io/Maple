//! The live chain's sRGB gamma encode and Auto Profile look as one pass (#6242).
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
    _pad0: u32,
    _pad1: u32,
}

/// sRGB gamma → (Auto curve) → (residual LUT) in one dispatch, gated exactly
/// as the live builder gates the separate passes: the look stages only for a
/// RAW shape with fitted artifacts.
pub(crate) struct GammaLookPass<'a> {
    curve: Option<Cow<'a, [f32]>>,
    lut: Option<(usize, Cow<'a, [f32]>)>,
}

impl<'a> GammaLookPass<'a> {
    /// `None` when neither look stage is engaged: the tail is plain sRGB gamma.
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
        (curve.is_some() || lut.is_some()).then_some(Self { curve, lut })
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
            _pad0: 0,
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

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "gamma_look/tests.rs"]
mod tests;
