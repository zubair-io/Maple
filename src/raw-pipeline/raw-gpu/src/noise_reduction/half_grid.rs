//! Native-density half-resolution chroma grid (#6018), the GPU twin of
//! raw-core's `noise_reduction_half_res.rs` for a whole frame.

use crate::context::GpuContext;
use crate::spatial::{alloc_plane, encode_simple, Plane};

/// Mirror of raw-core's `DESPECKLE_FULL_AMOUNT` (the default `nr_color`).
const DESPECKLE_FULL_AMOUNT: f32 = 25.0;

/// Mirror of raw-core's `DESPECKLE_MARGIN`.
const DESPECKLE_MARGIN: f32 = 0.005;

/// Mirror of `raw_core::stages::noise_reduction::is_native_density`.
pub(super) fn is_native_density(scale: f32) -> bool {
    !scale.is_finite() || scale <= 0.0 || scale >= 1.0
}

/// Mirror of `raw_core::stages::noise_reduction::upright_grid_origin` for a
/// whole frame at origin `(0, 0)`, as grid parities: an axis the EXIF tag
/// reverses moves the grid by one pixel when its length is odd.
pub(super) fn upright_grid_offset(orientation: u32, width: u32, height: u32) -> (u32, u32) {
    let reversed_x = matches!(orientation, 2 | 3 | 7 | 8);
    let reversed_y = matches!(orientation, 3 | 4 | 6 | 7);
    (
        u32::from(reversed_x) * (width % 2),
        u32::from(reversed_y) * (height % 2),
    )
}

/// `box_down` / `upsample_residual` uniform (#6018). 48 bytes.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct HalfParams {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) half_width: u32,
    pub(super) half_height: u32,
    pub(super) residual_weight: f32,
    pub(super) despeckle_strength: f32,
    pub(super) despeckle_margin: f32,
    /// Parity of the buffer's first pixel in the upright frame's grid.
    pub(super) offset_x: u32,
    pub(super) offset_y: u32,
    _pad: [u32; 3],
}

/// The 2×2 block grid of a whole frame uploaded in the order `orientation`
/// (an EXIF tag) takes to upright, mirroring raw-core's
/// `noise_reduction_half_res.rs` at `upright_grid_origin`.
pub(super) struct HalfGrid {
    pub(super) params: HalfParams,
}

impl HalfGrid {
    pub(super) fn new(width: u32, height: u32, amount: f32, orientation: u32) -> Self {
        let (offset_x, offset_y) = upright_grid_offset(orientation, width, height);
        let blocks = |len: u32, offset: u32| (len + offset).div_ceil(2);
        Self {
            params: HalfParams {
                width,
                height,
                half_width: blocks(width, offset_x),
                half_height: blocks(height, offset_y),
                residual_weight: 1.0 - (amount / 100.0).clamp(0.0, 1.0),
                despeckle_strength: (amount / DESPECKLE_FULL_AMOUNT).clamp(0.0, 1.0),
                despeckle_margin: DESPECKLE_MARGIN,
                offset_x,
                offset_y,
                _pad: [0; 3],
            },
        }
    }

    pub(super) fn box_down(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        plane: &Plane,
    ) -> Plane {
        let HalfParams {
            half_width,
            half_height,
            ..
        } = self.params;
        let half = alloc_plane(ctx, half_width, half_height, "nr-half");
        encode_simple(
            ctx,
            encoder,
            ctx.nr_box_down_pipeline(),
            bytemuck::bytes_of(&self.params),
            &[plane.as_ref(), &half],
            half_width * half_height,
            "nr-box-down",
        );
        half
    }

    pub(super) fn upsample_residual(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        native: &Plane,
        noisy: &Plane,
        denoised: &Plane,
    ) -> Plane {
        let (width, height) = (self.params.width, self.params.height);
        let output = alloc_plane(ctx, width, height, "nr-upsampled");
        encode_simple(
            ctx,
            encoder,
            ctx.nr_upsample_residual_pipeline(),
            bytemuck::bytes_of(&self.params),
            &[native.as_ref(), noisy.as_ref(), denoised.as_ref(), &output],
            width * height,
            "nr-upsample-residual",
        );
        output
    }
}
