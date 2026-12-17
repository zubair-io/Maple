//! ABI-layout export for the hand-mirrored C# structs (#3221).
//! Wire format: `size=<bytes>;<field>=<offset>;…` in declaration order.
//! Asserted against `Marshal.SizeOf` / `Marshal.OffsetOf` in `RawFfiLayoutTests`.

use core::mem::{offset_of, size_of};
use std::ffi::CStr;
use std::os::raw::c_char;

/// `size=N;field=off;…` for one struct. Each field name is spelled once,
/// and `offset_of!` refuses to compile for a name that is not a field.
macro_rules! layout {
    ($ty:path { $($field:ident),* $(,)? }) => {{
        let mut out = format!("size={}", size_of::<$ty>());
        $(
            out.push_str(&format!(";{}={}", stringify!($field), offset_of!($ty, $field)));
        )*
        out
    }};
}

#[cfg(feature = "gpu")]
#[path = "abi_layout_gpu.rs"]
mod gpu;

/// The layout description for `name`, or `None` for a struct this crate
/// does not export a layout for (including the GPU-gated ones in a build
/// without the `gpu` feature).
pub(crate) fn describe(name: &str) -> Option<String> {
    match name {
        "MapleScopeStats" => Some(layout!(crate::scope_stats::MapleScopeStats {
            frame,
            total,
            _pad,
            bins_ptr,
            bins_len,
            snapshot_width,
            snapshot_height,
            snapshot_len,
            snapshot_ptr
        })),
        "MapleAdjustmentParams" => {
            Some(layout!(crate::scene_linear_chain::MapleAdjustmentParams {
                temperature,
                tint,
                exposure,
                contrast,
                highlights,
                shadows,
                whites,
                blacks,
                vibrance,
                saturation,
                clarity,
                texture,
                nr_luminance,
                dehaze,
                decoded_temperature,
                decoded_tint,
                skip_agx,
                look_mode,
                brightness,
                vignette_amount,
                vignette_feather,
                grain_amount,
                grain_size,
                grain_roughness,
                split_tone_shadow_hue,
                split_tone_shadow_saturation,
                split_tone_highlight_hue,
                split_tone_highlight_saturation,
                split_tone_balance,
                hsl_hue_red,
                hsl_hue_orange,
                hsl_hue_yellow,
                hsl_hue_green,
                hsl_hue_aqua,
                hsl_hue_blue,
                hsl_hue_purple,
                hsl_hue_magenta,
                hsl_sat_red,
                hsl_sat_orange,
                hsl_sat_yellow,
                hsl_sat_green,
                hsl_sat_aqua,
                hsl_sat_blue,
                hsl_sat_purple,
                hsl_sat_magenta,
                hsl_lum_red,
                hsl_lum_orange,
                hsl_lum_yellow,
                hsl_lum_green,
                hsl_lum_aqua,
                hsl_lum_blue,
                hsl_lum_purple,
                hsl_lum_magenta,
                target_primaries,
                input_shape,
                noise_profile_ptr,
                noise_profile_len,
                iso,
                wb_frame_m_cold,
                wb_frame_cct_cold,
                wb_frame_m_warm,
                wb_frame_cct_warm,
                wb_frame_scene_cct,
                wb_frame_as_shot_tint,
                wb_frame_render_cm,
                wb_frame_render_forward_matrix,
                wb_frame_render_scene_white_xyz,
                wb_frame_render_cm_cold,
                wb_frame_render_cct_cold,
                wb_frame_render_cm_warm,
                wb_frame_render_cct_warm,
                wb_frame_render_fm_cold,
                wb_frame_render_fm_warm,
                bw_active,
                bw_mix_red,
                bw_mix_orange,
                bw_mix_yellow,
                bw_mix_green,
                bw_mix_aqua,
                bw_mix_blue,
                bw_mix_purple,
                bw_mix_magenta,
                color_grade_shadow_luminance,
                color_grade_midtone_hue,
                color_grade_midtone_saturation,
                color_grade_midtone_luminance,
                color_grade_highlight_luminance,
                color_grade_global_hue,
                color_grade_global_saturation,
                color_grade_global_luminance,
                sharpen_amount,
                sharpen_radius,
                sharpen_detail,
                sharpen_masking,
                nr_color,
                local_adjustments_ptr,
                local_adjustments_len,
                defringe_purple_amount,
                defringe_purple_hue_lo,
                defringe_purple_hue_hi,
                defringe_green_amount,
                defringe_green_hue_lo,
                defringe_green_hue_hi,
                whites_anchor_ev,
                nr_sampling_scale,
                wb_method,
                color_grade_blending,
                color_grade_shadow_edge,
                color_grade_highlight_edge,
                creative_ptr,
                wb_frame_render_individual_cold,
                wb_frame_render_individual_warm,
                nr_grid_origin_x,
                nr_grid_origin_y,
                richness,
                portra_400,
                portra_strength,
                portra_grain,
            }))
        }
        "MapleToneCurves" => Some(layout!(crate::scene_linear_chain_curves::MapleToneCurves {
            luma_ptr,
            luma_len,
            red_ptr,
            red_len,
            green_ptr,
            green_len,
            blue_ptr,
            blue_len,
            mode,
            display_luma_ptr,
            display_luma_len,
            display_red_ptr,
            display_red_len,
            display_green_ptr,
            display_green_len,
            display_blue_ptr,
            display_blue_len,
            parametric_highlights,
            parametric_lights,
            parametric_darks,
            parametric_shadows,
            parametric_shadow_split,
            parametric_midtone_split,
            parametric_highlight_split,
            color_curve_hue_vs_hue_ptr,
            color_curve_hue_vs_hue_len,
            color_curve_hue_vs_sat_ptr,
            color_curve_hue_vs_sat_len,
            color_curve_hue_vs_luma_ptr,
            color_curve_hue_vs_luma_len,
            color_curve_luma_vs_sat_ptr,
            color_curve_luma_vs_sat_len,
            color_curve_sat_vs_sat_ptr,
            color_curve_sat_vs_sat_len,
            color_curve_sat_vs_luma_ptr,
            color_curve_sat_vs_luma_len,
        })),
        "MapleSceneLinearBufferF32" => Some(layout!(crate::buffers::MapleSceneLinearBufferF32 {
            f32_rgba,
            len_bytes,
            channels,
            bytes_per_pixel,
            width,
            height,
            noise_profile_data,
            noise_profile_len,
            iso,
            wb_frame_m_cold,
            wb_frame_cct_cold,
            wb_frame_m_warm,
            wb_frame_cct_warm,
            wb_frame_scene_cct,
            wb_frame_as_shot_tint,
            wb_frame_render_cm,
            wb_frame_render_forward_matrix,
            wb_frame_render_scene_white_xyz,
            wb_frame_render_cm_cold,
            wb_frame_render_cct_cold,
            wb_frame_render_cm_warm,
            wb_frame_render_cct_warm,
            wb_frame_render_fm_cold,
            wb_frame_render_fm_warm,
            ae_gain,
            has_lens_corrections,
            lens_correction_ca_inert,
            lens_correction_distortion_inert,
            camera_support_json,
            whites_anchor_ev,
            nr_sampling_scale,
            wb_frame_render_individual_cold,
            wb_frame_render_individual_warm,
            nr_grid_origin_x,
            nr_grid_origin_y,
        })),
        "MapleCreativeTable" => Some(layout!(crate::capture_creative::MapleCreativeTable {
            offset,
            dims,
            srgb,
        })),
        "MapleCaptureCreative" => Some(layout!(crate::capture_creative::MapleCaptureCreative {
            present,
            highlight_recovery,
            ae_gain,
            as_shot_neutral,
            illuminant,
            illuminant_cct,
            color_matrix,
            has_forward_matrix,
            forward_matrix,
            scene_cct,
            scene_white_xyz,
            has_cm_endpoints,
            cm_cold,
            cct_cold,
            cm_warm,
            cct_warm,
            has_fm_cold,
            fm_cold,
            has_fm_warm,
            fm_warm,
            has_frame,
            frame_has_endpoints,
            frame_m_cold,
            frame_cct_cold,
            frame_m_warm,
            frame_cct_warm,
            frame_cm_as_shot,
            frame_scene_cct,
            frame_scene_tint,
            frame_render_cm,
            as_shot_table,
            hsm,
            cold,
            warm,
            look,
            tables,
            tables_len,
            individual_cold,
            individual_warm,
        })),
        "MapleCaptureBufferF32" => Some(layout!(crate::capture_creative::MapleCaptureBufferF32 {
            scene,
            creative,
        })),
        "MapleAutoAdjustments" => Some(layout!(crate::auto_adjustments::MapleAutoAdjustments {
            exposure,
            temperature,
            tint,
            contrast,
            highlights,
            shadows,
            whites,
            blacks,
        })),
        "MapleWbSample" => Some(layout!(crate::white_balance_sample::MapleWbSample {
            temperature,
            tint,
            algorithm_version,
        })),
        "MapleCanvasSize" => Some(layout!(crate::canvas_math::MapleCanvasSize {
            width,
            height
        })),
        "MapleCanvasPoint" => Some(layout!(crate::canvas_math::MapleCanvasPoint { x, y })),
        "MapleCanvasRect" => Some(layout!(crate::canvas_math::MapleCanvasRect {
            x,
            y,
            width,
            height,
        })),
        "MapleCanvasInsets" => Some(layout!(crate::canvas_zoom_insets::MapleCanvasInsets {
            top,
            left,
            bottom,
            right,
        })),
        "MapleCanvasZoomContext" => Some(layout!(crate::canvas_zoom::MapleCanvasZoomContext {
            viewport_points,
            native_image_size,
            display_scale,
            insets,
            has_pan_insets,
            pan_insets,
        })),
        "MapleCanvasZoomState" => Some(layout!(crate::canvas_zoom::MapleCanvasZoomState {
            pixel_scale,
            pan_offset,
            base_pan,
            has_drag_translation_base,
            drag_translation_base,
            has_pinch_start_scale,
            pinch_start_scale,
            pinch_start_pan,
            pinch_start_centroid,
            pinch_last_centroid,
            fills_viewport,
            pinch_start_magnification,
            pinch_last_magnification,
            has_drag_last_translation,
            drag_last_translation,
        })),
        "MapleCanvasZoomTransition" => {
            Some(layout!(crate::canvas_zoom::MapleCanvasZoomTransition {
                state,
                handled
            }))
        }
        "MapleCanvasMathInput" => Some(layout!(crate::canvas_math::MapleCanvasMathInput {
            viewport_px,
            native_image_size,
            pixel_scale,
            pan_offset,
            display_scale,
        })),
        "MapleCanvasMathResult" => Some(layout!(crate::canvas_math::MapleCanvasMathResult {
            has_image_extent,
            image_extent,
            fit_pixel_scale,
            fill_pixel_scale,
            effective_pixel_scale,
            has_display_frame,
            display_frame_in_points,
            has_fast_target,
            fast_target_size,
            has_refined_target,
            refined_target_size,
            visible_source_rect,
        })),
        #[cfg(feature = "gpu")]
        _ => gpu::describe(name),
        #[cfg(not(feature = "gpu"))]
        _ => None,
    }
}

/// Write the layout description of `struct_name` into `out_buf` and `out_len`.
/// Returns 0 on success; 1 if unknown; 2 if `out_cap` is too small; -1 on null/invalid UTF-8.
#[no_mangle]
pub unsafe extern "C" fn maple_abi_layout(
    struct_name: *const c_char,
    out_buf: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> i32 {
    crate::error::catch_panic_rc("maple_abi_layout", || {
        if struct_name.is_null() || out_buf.is_null() || out_len.is_null() {
            return -1;
        }
        let Ok(name) = CStr::from_ptr(struct_name).to_str() else {
            return -1;
        };
        let Some(text) = describe(name) else {
            *out_len = 0;
            return 1;
        };
        *out_len = text.len();
        if text.len() > out_cap {
            return 2;
        }
        std::ptr::copy_nonoverlapping(text.as_ptr(), out_buf, text.len());
        0
    })
}

#[cfg(test)]
#[path = "abi_layout_tests.rs"]
mod tests;
