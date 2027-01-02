use crate::{pipeline::RenderQuality, xmp::AdjustmentModel};

/// The inputs of one develop's camera buffer. An edit applied after that buffer
/// is listed in `late` and leaves the key unchanged; a field missing from the
/// list only costs a fresh develop.
#[derive(PartialEq)]
pub(super) struct CameraKey {
    model: AdjustmentModel,
    quality: RenderQuality,
    max_long_edge: u32,
}

macro_rules! late {
    ($($field:ident),* $(,)?) => {
        #[allow(deprecated)]
        fn without_late_edits(model: &AdjustmentModel) -> AdjustmentModel {
            let default = AdjustmentModel::default();
            AdjustmentModel {
                $($field: default.$field,)*
                ..model.clone()
            }
        }

        #[cfg(test)]
        #[allow(deprecated)]
        pub(super) fn with_every_late_edit(mut model: AdjustmentModel) -> AdjustmentModel {
            use tests::Edited;
            $(model.$field = model.$field.edited();)*
            model
        }
    };
}

late![
    temperature,
    tint,
    temperature_seen,
    tint_seen,
    unresolved_auto_wb,
    wb_method,
    wb_scale_version,
    wb_source,
    wb_sample_x,
    wb_sample_y,
    wb_algorithm_version,
    exposure,
    brightness,
    contrast,
    highlights,
    shadows,
    whites,
    blacks,
    parametric_highlights,
    parametric_lights,
    parametric_darks,
    parametric_shadows,
    parametric_shadow_split,
    parametric_midtone_split,
    parametric_highlight_split,
    vibrance,
    saturation,
    clarity,
    texture,
    sharpen_amount,
    sharpen_radius,
    sharpen_detail,
    sharpen_masking,
    nr_luminance,
    nr_color,
    dehaze,
    vignette_amount,
    vignette_feather,
    grain_amount,
    grain_size,
    grain_roughness,
    film_look,
    film_strength,
    film_grain,
    split_tone_shadow_hue,
    split_tone_shadow_saturation,
    split_tone_highlight_hue,
    split_tone_highlight_saturation,
    split_tone_balance,
    color_grade_shadow_luminance,
    color_grade_midtone_hue,
    color_grade_midtone_saturation,
    color_grade_midtone_luminance,
    color_grade_highlight_luminance,
    color_grade_global_hue,
    color_grade_global_saturation,
    color_grade_global_luminance,
    hue_adjustment_red,
    hue_adjustment_orange,
    hue_adjustment_yellow,
    hue_adjustment_green,
    hue_adjustment_aqua,
    hue_adjustment_blue,
    hue_adjustment_purple,
    hue_adjustment_magenta,
    saturation_adjustment_red,
    saturation_adjustment_orange,
    saturation_adjustment_yellow,
    saturation_adjustment_green,
    saturation_adjustment_aqua,
    saturation_adjustment_blue,
    saturation_adjustment_purple,
    saturation_adjustment_magenta,
    luminance_adjustment_red,
    luminance_adjustment_orange,
    luminance_adjustment_yellow,
    luminance_adjustment_green,
    luminance_adjustment_aqua,
    luminance_adjustment_blue,
    luminance_adjustment_purple,
    luminance_adjustment_magenta,
    black_white,
    gray_mixer_red,
    gray_mixer_orange,
    gray_mixer_yellow,
    gray_mixer_green,
    gray_mixer_aqua,
    gray_mixer_blue,
    gray_mixer_purple,
    gray_mixer_magenta,
    local_adjustments,
    mask_rasters,
    tone_curve_mode,
    tone_curve_luma,
    tone_curve_red,
    tone_curve_green,
    tone_curve_blue,
    display_tone_curve_luma,
    display_tone_curve_red,
    display_tone_curve_green,
    display_tone_curve_blue,
    crop,
    perspective_vertical,
    perspective_horizontal,
    perspective_rotate,
    perspective_scale,
    perspective_aspect,
    perspective_x,
    perspective_y,
    defringe_purple_amount,
    defringe_purple_hue_lo,
    defringe_purple_hue_hi,
    defringe_green_amount,
    defringe_green_hue_lo,
    defringe_green_hue_hi,
    color_grade_blending,
    color_grade_shadow_edge,
    color_grade_highlight_edge,
    color_curve_hue_vs_hue,
    color_curve_hue_vs_sat,
    color_curve_hue_vs_luma,
    color_curve_luma_vs_sat,
    color_curve_sat_vs_sat,
    color_curve_sat_vs_luma,
    richness,
];

impl CameraKey {
    pub(super) fn new(model: &AdjustmentModel, quality: RenderQuality, max_long_edge: u32) -> Self {
        Self {
            model: without_late_edits(model),
            quality,
            max_long_edge,
        }
    }
}

#[cfg(test)]
#[path = "camera_key_tests.rs"]
pub(super) mod tests;
