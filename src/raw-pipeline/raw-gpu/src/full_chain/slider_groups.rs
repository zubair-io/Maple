//! Slider groups gathered off [`FullChainInputs`] into one stage's inputs.

use super::FullChainInputs;
use crate::color_grade::ColorGradeSliders;
use crate::hsl::HslPass;

/// The 8-band Oklab pass for these inputs. Built in one place so the live
/// chain's assembly gate and its stage-mask bit can never disagree about
/// whether the stage is engaged — `HslPass::is_noop` is what both consult.
pub(crate) fn hsl_pass_for(inputs: &FullChainInputs) -> HslPass {
    HslPass {
        hue: inputs.hsl_hue,
        sat: inputs.hsl_sat,
        lum: inputs.hsl_lum,
        bw_mix: inputs.bw_mix,
        bw_active: inputs.bw_active,
    }
}

/// Gather the sixteen colour-grading sliders off the chain inputs.
pub fn color_grade_sliders(inputs: &FullChainInputs) -> ColorGradeSliders {
    ColorGradeSliders {
        shadow: [
            inputs.split_tone_shadow_hue,
            inputs.split_tone_shadow_saturation,
            inputs.color_grade_shadow_luminance,
        ],
        midtone: [
            inputs.color_grade_midtone_hue,
            inputs.color_grade_midtone_saturation,
            inputs.color_grade_midtone_luminance,
        ],
        highlight: [
            inputs.split_tone_highlight_hue,
            inputs.split_tone_highlight_saturation,
            inputs.color_grade_highlight_luminance,
        ],
        global: [
            inputs.color_grade_global_hue,
            inputs.color_grade_global_saturation,
            inputs.color_grade_global_luminance,
        ],
        balance: inputs.split_tone_balance,
        blending: inputs.color_grade_blending,
        shadow_edge: inputs.color_grade_shadow_edge,
        highlight_edge: inputs.color_grade_highlight_edge,
    }
}
