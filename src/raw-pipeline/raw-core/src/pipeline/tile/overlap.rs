//! Per-render overlap calculator for the tile path (#1157, tone-zoom design
//! § 5.3 — the exact-overlap half of the stage-class plan).
//!
//! Every stage the tile chain runs that gathers from neighbouring pixels
//! contributes its stencil reach here, and the pad the entry linearises
//! around the requested rect is the SUM of the reaches of the stages that
//! will actually run for this model — stages cascade (each reads the
//! previous one's output), so their reaches add rather than overlap. A
//! slider at zero contributes nothing; a slider whose reach scales with the
//! frame (the highlights/shadows detail mask, #2476) contributes its reach
//! at the tile's develop resolution.
//!
//! [`TILE_OVERLAP_PX`] stays as the floor, so no existing render gets a
//! smaller pad. Guided highlight recovery contributes its developed-pixel
//! support even at defaults; the calculator grows the pad for the stages
//! that need more — capture sharpening (~96 px at the σ = 8 clamp) and the
//! S/H mask at deep zoom (hundreds of px on a 100 MP frame), both of which
//! were rejected at the entry before this existed.
//!
//! Each reach is the stage's own number, exported from the stage module so
//! this table cannot drift from the kernel it describes. What is NOT here:
//! dehaze, a point operation given the frame's proxy haze maps (#3287); and
//! BM3D deep denoise (frame-anchored patch grid, #1105) and unsupported
//! OpcodeList3 (#1932), which stay rejected by `guards.rs`.

use super::TILE_OVERLAP_PX;
use crate::image::RawImage;
use crate::pipeline::capture_sharpening_helper::capture_sharpening_params_from_model;
use crate::stages::local_adjustments::spatial;
use crate::stages::{
    capture_sharpening, clarity, defringe, noise_reduction, scene_tone_controls, sharpen, texture,
};
use crate::types::PartialAdjustments;
use crate::xmp::AdjustmentModel;

/// Reach of the stages that run before the chain is in scene-linear space
/// and whose stencils are fixed: demosaic (2 px), hot-pixel suppression
/// (radius 2 on Bayer), and the chroma prefilter (±4 px). Counted in
/// developed pixels even though the first two run on the mosaic — for a
/// half-res develop that over-pads by a few pixels, which is the safe
/// direction.
const PRE_SCENE_REACH_PX: usize = 2 + 2 + 4;

/// The pad, in MOSAIC pixels per edge, for one tile render of `model`.
///
/// `mask_long_edge` is the full frame's long edge at the develop resolution
/// (the S/H mask anchor, #2476) and `divisor` the demosaic divisor (2 for a
/// half-res `Preview`, else 1): every reach below is measured in developed
/// pixels and converted back to mosaic pixels through it.
pub(super) fn tile_overlap_px(
    raw: Option<&RawImage>,
    model: &AdjustmentModel,
    mask_long_edge: usize,
    divisor: u32,
) -> u32 {
    let qd = divisor.max(1);
    let warp_reach = raw
        .and_then(|r| r.opcode_list3.as_ref())
        .map(|(list, _aa)| {
            if list.opcodes.len() == 1 {
                if let crate::pipeline::pano::opcodes::PanoOpcode::WarpRectilinear(w) =
                    &list.opcodes[0]
                {
                    let r = raw.unwrap();
                    let full_dims = (r.width / qd, r.height / qd);
                    let distortion =
                        crate::pipeline::pano::opcode_apply::LensCorrectionScales::from_model(
                            model,
                        )
                        .distortion;
                    return crate::pipeline::pano::opcode_apply::warp_rectilinear_reach_px(
                        w, full_dims, distortion,
                    );
                }
            }
            0
        })
        .unwrap_or_else(|| raw.map_or(0, |r| crate::lens_profile::reach_for_raw(r, model, qd)));
    let sum: usize = PRE_SCENE_REACH_PX
        + crate::stages::highlight_recovery::stencil_reach_px(model.highlight_recovery)
        + warp_reach
        + capture_sharpening_params_from_model(model)
            .map(|p| capture_sharpening::stencil_reach_px(&p))
            .unwrap_or(0)
        + scene_linear_chain_reach_px(model, mask_long_edge);
    let mosaic_px = (sum as u32).saturating_mul(qd);
    TILE_OVERLAP_PX.max(mosaic_px)
}

/// Summed reach of the spatial stages the per-tick scene-linear chain runs,
/// for a buffer whose full frame has long edge `mask_long_edge`: what a
/// windowed chain patch must carry around its published rect (#5169).
pub(crate) fn scene_linear_chain_reach_px(model: &AdjustmentModel, mask_long_edge: usize) -> usize {
    scene_tone_controls::sh_mask_reach_px(mask_long_edge, model)
        + engaged(model.clarity, clarity::CLARITY_GUIDED_REACH_PX)
        + engaged(model.texture, texture::TEXTURE_GUIDED_REACH_PX)
        + defringe::params_from_model(model)
            .map(|_| defringe::DEFRINGE_REACH_PX)
            .unwrap_or(0)
        + local_spatial_reach_px(model)
        + tail_reach_px(model)
}

/// The most [`scene_linear_chain_reach_px`] can become while sliders move:
/// every global stage at full, and every control of each layer that engages
/// one. A host that holds a cut of the frame sizes its margin by this, so no
/// slider asks for a new cut (#6933). Runs on render ticks, so it only borrows.
pub(crate) fn scene_linear_chain_full_reach_px(
    model: &AdjustmentModel,
    mask_long_edge: usize,
) -> usize {
    const MAX_SHARPEN_RADIUS: f32 = 3.0;
    let every = PartialAdjustments {
        clarity: Some(100.0),
        texture: Some(100.0),
        sharpness: Some(100.0),
        luminance_noise: Some(100.0),
        defringe: Some(100.0),
        ..Default::default()
    };
    let layers = model
        .local_adjustments
        .iter()
        .filter(|layer| spatial::stencil_reach_px(&layer.adjustments) > 0)
        .count();
    // Highlights and shadows each blur the mask, one after the other.
    2 * scene_tone_controls::sh_mask_blur_radius(mask_long_edge)
        + clarity::CLARITY_GUIDED_REACH_PX
        + texture::TEXTURE_GUIDED_REACH_PX
        + defringe::DEFRINGE_REACH_PX
        + layers * spatial::stencil_reach_px(&every)
        + sharpen::stencil_reach_px(MAX_SHARPEN_RADIUS)
        + noise_reduction::LUMA_REACH_PX
        + noise_reduction::HALF_RES_CHROMA_REACH_PX
}

/// Reach of the per-mask spatial controls (#3407). Every layer's engaged
/// controls cascade on that layer's own scratch buffer, and layers cascade
/// on each other, so the whole stack's reaches add — the same additive rule
/// the global stages above follow. A layer's per-mask dehaze adds nothing:
/// it recovers from the frame's per-layer haze map (#3287).
fn local_spatial_reach_px(model: &AdjustmentModel) -> usize {
    model
        .local_adjustments
        .iter()
        .map(|layer| spatial::stencil_reach_px(&layer.adjustments))
        .sum()
}

/// Remaining reach after texture, local adjustments, and vignette. Earlier
/// stages have consumed their halo; late NLM need not process those pixels.
pub(super) fn tail_reach_px(model: &AdjustmentModel) -> usize {
    engaged(
        model.sharpen_amount,
        sharpen::stencil_reach_px(model.sharpen_radius),
    ) + engaged(model.nr_luminance, noise_reduction::LUMA_REACH_PX)
        + engaged(model.nr_color, noise_reduction::HALF_RES_CHROMA_REACH_PX)
}

/// A stage's reach counts only when its slider engages it — the same
/// `|amount| < 1e-3` early-exit every one of these stages uses.
fn engaged(amount: f32, reach: usize) -> usize {
    if amount.abs() < 1e-3 {
        0
    } else {
        reach
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guided_default_counts_complete_cell_support() {
        let model = AdjustmentModel::default();
        assert_eq!(tile_overlap_px(None, &model, 6000, 1), 8 + 47 + 2 + 4 + 13);
        assert_eq!(
            tile_overlap_px(None, &model, 3000, 2),
            2 * (8 + 47 + 2 + 4 + 13)
        );
        let off = AdjustmentModel {
            highlight_recovery: crate::xmp::HighlightRecoveryMode::Off,
            ..model
        };
        assert_eq!(tile_overlap_px(None, &off, 6000, 1), TILE_OVERLAP_PX);
    }

    /// A layer engaging clarity/texture/sharpness/noise widens the pad by
    /// exactly those stages' reaches (#3407); a point-only layer adds none.
    #[test]
    fn per_mask_spatial_controls_widen_the_pad() {
        use crate::types::{LocalAdjustment, PartialAdjustments, Point2};
        let quiet = AdjustmentModel {
            highlight_recovery: crate::xmp::HighlightRecoveryMode::Off,
            sharpen_amount: 0.0,
            nr_color: 0.0,
            ..AdjustmentModel::default()
        };
        let layer = |a: PartialAdjustments| {
            LocalAdjustment::radial(Point2::new(0.5, 0.5), Point2::new(0.2, 0.2), a)
        };

        let point_only = AdjustmentModel {
            local_adjustments: vec![layer(PartialAdjustments {
                exposure: Some(1.0),
                ..Default::default()
            })],
            ..quiet.clone()
        };
        assert_eq!(tile_overlap_px(None, &point_only, 6000, 1), TILE_OVERLAP_PX);

        let spatial_layer = AdjustmentModel {
            local_adjustments: vec![layer(PartialAdjustments {
                clarity: Some(40.0),
                texture: Some(20.0),
                sharpness: Some(50.0),
                luminance_noise: Some(30.0),
                defringe: Some(60.0),
                ..Default::default()
            })],
            ..quiet.clone()
        };
        // pre-scene 8 + clarity 40 + texture 4 + sharpen (⌈3·1⌉ + 1) + nr
        // luma 4 + defringe 1 = 61, past the 48-px floor.
        assert_eq!(
            tile_overlap_px(None, &spatial_layer, 6000, 1),
            8 + 40 + 4 + 4 + 4 + 1
        );
    }

    #[test]
    fn sliders_at_zero_contribute_nothing_and_engaged_reaches_add() {
        let quiet = AdjustmentModel {
            highlight_recovery: crate::xmp::HighlightRecoveryMode::Off,
            sharpen_amount: 0.0,
            nr_color: 0.0,
            ..AdjustmentModel::default()
        };
        assert_eq!(tile_overlap_px(None, &quiet, 6000, 1), TILE_OVERLAP_PX);

        // Capture sharpening at the σ clamp: 2 iterations × 2 blurs × ⌈3σ⌉ = 96,
        // plus pre-scene 8 → 104 > 48.
        let capture = AdjustmentModel {
            capture_sharpening_amount: 50.0,
            capture_sharpening_sigma: 8.0,
            ..quiet.clone()
        };
        assert_eq!(tile_overlap_px(None, &capture, 6000, 1), 104);
        for (purple, green) in [(20.0, 0.0), (0.0, 20.0), (20.0, 20.0)] {
            let defringed = AdjustmentModel {
                defringe_purple_amount: purple,
                defringe_green_amount: green,
                ..capture.clone()
            };
            assert_eq!(tile_overlap_px(None, &defringed, 6000, 1), 105);
            assert_eq!(tile_overlap_px(None, &defringed, 3000, 2), 210);
        }

        // Every spatial slider engaged on a 6000-px frame at 100%: pre 8 +
        // capture 96 + S/H (2 × 135) + clarity 40 + texture 4 + sharpen (⌈3·3⌉
        // + 1) + nr luma 4 + half-res nr chroma 13.
        let everything = AdjustmentModel {
            highlights: -30.0,
            shadows: 30.0,
            clarity: 20.0,
            texture: 20.0,
            sharpen_amount: 40.0,
            sharpen_radius: 3.0,
            nr_luminance: 20.0,
            nr_color: 25.0,
            ..capture.clone()
        };
        assert_eq!(
            tile_overlap_px(None, &everything, 6000, 1),
            8 + 96 + 2 * 135 + 40 + 4 + 10 + 4 + 13
        );
        // A half-res develop measures the same reaches in developed pixels,
        // so the mosaic pad doubles.
        assert_eq!(
            tile_overlap_px(None, &everything, 3000, 2),
            2 * (8 + 96 + 2 * 68 + 40 + 4 + 10 + 4 + 13)
        );
    }
}
