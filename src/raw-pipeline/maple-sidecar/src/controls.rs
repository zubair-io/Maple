//! The initial Linux editing surface; values/ranges/defaults stay in raw-core.

use raw_core::types::adjustment::{
    AdjustmentModel, FieldSpec, WbSource, ADJUSTMENT_SCHEMA, TRANSFER_XMP_ATTRIBUTES,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Light,
    Color,
    Effects,
    Detail,
    Film,
    Hsl,
    Grade,
    Curve,
    Lens,
    Geometry,
}

macro_rules! controls {
    ($(($variant:ident, $field:ident, $label:literal, $group:ident)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Control { $($variant),+ }
        impl Control {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub fn name(self) -> &'static str { match self { $(Self::$variant => stringify!($field)),+ } }
            pub fn label(self) -> &'static str { match self { $(Self::$variant => $label),+ } }
            pub fn group(self) -> Group { match self { $(Self::$variant => Group::$group),+ } }
            pub fn xmp(self) -> &'static str {
                TRANSFER_XMP_ATTRIBUTES.iter().find(|(name, _)| *name == self.name()).expect("Control has a canonical XMP wire key").1[0]
            }
            pub fn get(self, model: &AdjustmentModel) -> f32 { match self { $(Self::$variant => model.$field),+ } }
            fn assign(self, model: &mut AdjustmentModel, value: f32) { match self { $(Self::$variant => model.$field = value),+ } }
        }
    };
}

controls!(
    (Temperature, temperature, "Temperature", Color),
    (Tint, tint, "Tint", Color),
    (Exposure, exposure, "Exposure", Light),
    (Brightness, brightness, "Brightness", Light),
    (Contrast, contrast, "Contrast", Light),
    (Highlights, highlights, "Highlights", Light),
    (Shadows, shadows, "Shadows", Light),
    (Whites, whites, "Whites", Light),
    (Blacks, blacks, "Blacks", Light),
    (Vibrance, vibrance, "Vibrance", Color),
    (Saturation, saturation, "Saturation", Color),
    (Richness, richness, "Richness", Color),
    (Clarity, clarity, "Clarity", Effects),
    (Texture, texture, "Texture", Effects),
    (Dehaze, dehaze, "Dehaze", Effects),
    (SharpenAmount, sharpen_amount, "Sharpening", Detail),
    (SharpenRadius, sharpen_radius, "Radius", Detail),
    (SharpenDetail, sharpen_detail, "Detail", Detail),
    (SharpenMasking, sharpen_masking, "Masking", Detail),
    (NrLuminance, nr_luminance, "Luminance noise", Detail),
    (NrColor, nr_color, "Color noise", Detail),
    (FilmStrength, film_strength, "Strength", Film),
    (
        LensDistortion,
        lens_correction_distortion,
        "Distortion",
        Lens
    ),
    (
        LensChromaticAberration,
        lens_correction_ca,
        "Chromatic aberration",
        Lens
    ),
    (
        LensVignetting,
        lens_correction_vignetting,
        "Vignetting",
        Lens
    ),
    (
        PerspectiveVertical,
        perspective_vertical,
        "Vertical",
        Geometry
    ),
    (
        PerspectiveHorizontal,
        perspective_horizontal,
        "Horizontal",
        Geometry
    ),
    (PerspectiveRotate, perspective_rotate, "Rotate", Geometry),
    (PerspectiveScale, perspective_scale, "Scale", Geometry),
    (PerspectiveAspect, perspective_aspect, "Aspect", Geometry),
    (PerspectiveX, perspective_x, "X Offset", Geometry),
    (PerspectiveY, perspective_y, "Y Offset", Geometry),
    (
        ParametricHighlights,
        parametric_highlights,
        "Highlights",
        Curve
    ),
    (ParametricLights, parametric_lights, "Lights", Curve),
    (ParametricDarks, parametric_darks, "Darks", Curve),
    (ParametricShadows, parametric_shadows, "Shadows", Curve),
    (
        ParametricShadowSplit,
        parametric_shadow_split,
        "Shadow split",
        Curve
    ),
    (
        ParametricMidtoneSplit,
        parametric_midtone_split,
        "Midtone split",
        Curve
    ),
    (
        ParametricHighlightSplit,
        parametric_highlight_split,
        "Highlight split",
        Curve
    ),
    (HueRed, hue_adjustment_red, "Hue", Hsl),
    (SaturationRed, saturation_adjustment_red, "Saturation", Hsl),
    (LuminanceRed, luminance_adjustment_red, "Luminance", Hsl),
    (HueOrange, hue_adjustment_orange, "Hue", Hsl),
    (
        SaturationOrange,
        saturation_adjustment_orange,
        "Saturation",
        Hsl
    ),
    (
        LuminanceOrange,
        luminance_adjustment_orange,
        "Luminance",
        Hsl
    ),
    (HueYellow, hue_adjustment_yellow, "Hue", Hsl),
    (
        SaturationYellow,
        saturation_adjustment_yellow,
        "Saturation",
        Hsl
    ),
    (
        LuminanceYellow,
        luminance_adjustment_yellow,
        "Luminance",
        Hsl
    ),
    (HueGreen, hue_adjustment_green, "Hue", Hsl),
    (
        SaturationGreen,
        saturation_adjustment_green,
        "Saturation",
        Hsl
    ),
    (LuminanceGreen, luminance_adjustment_green, "Luminance", Hsl),
    (HueAqua, hue_adjustment_aqua, "Hue", Hsl),
    (
        SaturationAqua,
        saturation_adjustment_aqua,
        "Saturation",
        Hsl
    ),
    (LuminanceAqua, luminance_adjustment_aqua, "Luminance", Hsl),
    (HueBlue, hue_adjustment_blue, "Hue", Hsl),
    (
        SaturationBlue,
        saturation_adjustment_blue,
        "Saturation",
        Hsl
    ),
    (LuminanceBlue, luminance_adjustment_blue, "Luminance", Hsl),
    (HuePurple, hue_adjustment_purple, "Hue", Hsl),
    (
        SaturationPurple,
        saturation_adjustment_purple,
        "Saturation",
        Hsl
    ),
    (
        LuminancePurple,
        luminance_adjustment_purple,
        "Luminance",
        Hsl
    ),
    (HueMagenta, hue_adjustment_magenta, "Hue", Hsl),
    (
        SaturationMagenta,
        saturation_adjustment_magenta,
        "Saturation",
        Hsl
    ),
    (
        LuminanceMagenta,
        luminance_adjustment_magenta,
        "Luminance",
        Hsl
    ),
    (ShadowsHue, split_tone_shadow_hue, "Hue", Grade),
    (
        ShadowsSaturation,
        split_tone_shadow_saturation,
        "Saturation",
        Grade
    ),
    (ShadowsLuminance, color_grade_shadow_luminance, "Lum", Grade),
    (MidtonesHue, color_grade_midtone_hue, "Hue", Grade),
    (
        MidtonesSaturation,
        color_grade_midtone_saturation,
        "Saturation",
        Grade
    ),
    (
        MidtonesLuminance,
        color_grade_midtone_luminance,
        "Lum",
        Grade
    ),
    (HighlightsHue, split_tone_highlight_hue, "Hue", Grade),
    (
        HighlightsSaturation,
        split_tone_highlight_saturation,
        "Saturation",
        Grade
    ),
    (
        HighlightsLuminance,
        color_grade_highlight_luminance,
        "Lum",
        Grade
    ),
    (GlobalHue, color_grade_global_hue, "Hue", Grade),
    (
        GlobalSaturation,
        color_grade_global_saturation,
        "Saturation",
        Grade
    ),
    (GlobalLuminance, color_grade_global_luminance, "Lum", Grade),
    (GradeBalance, split_tone_balance, "Balance", Grade),
    (GradeBlending, color_grade_blending, "Blending", Grade),
    (ShadowEdge, color_grade_shadow_edge, "Shadow Edge", Grade),
    (
        HighlightEdge,
        color_grade_highlight_edge,
        "Highlight Edge",
        Grade
    ),
);

/// The HSL mixer's bands in `stages::hsl::HUE_CENTERS_DEG` order, each with its hue,
/// saturation and luminance controls.
pub const HSL_BANDS: [(&str, [Control; 3]); 8] = [
    (
        "Red",
        [
            Control::HueRed,
            Control::SaturationRed,
            Control::LuminanceRed,
        ],
    ),
    (
        "Orange",
        [
            Control::HueOrange,
            Control::SaturationOrange,
            Control::LuminanceOrange,
        ],
    ),
    (
        "Yellow",
        [
            Control::HueYellow,
            Control::SaturationYellow,
            Control::LuminanceYellow,
        ],
    ),
    (
        "Green",
        [
            Control::HueGreen,
            Control::SaturationGreen,
            Control::LuminanceGreen,
        ],
    ),
    (
        "Aqua",
        [
            Control::HueAqua,
            Control::SaturationAqua,
            Control::LuminanceAqua,
        ],
    ),
    (
        "Blue",
        [
            Control::HueBlue,
            Control::SaturationBlue,
            Control::LuminanceBlue,
        ],
    ),
    (
        "Purple",
        [
            Control::HuePurple,
            Control::SaturationPurple,
            Control::LuminancePurple,
        ],
    ),
    (
        "Magenta",
        [
            Control::HueMagenta,
            Control::SaturationMagenta,
            Control::LuminanceMagenta,
        ],
    ),
];

/// Colour grading's wheels, each zone's hue, saturation and luminance.
pub const GRADE_ZONES: [(&str, [Control; 3]); 4] = [
    (
        "Shadows",
        [
            Control::ShadowsHue,
            Control::ShadowsSaturation,
            Control::ShadowsLuminance,
        ],
    ),
    (
        "Midtones",
        [
            Control::MidtonesHue,
            Control::MidtonesSaturation,
            Control::MidtonesLuminance,
        ],
    ),
    (
        "Highlights",
        [
            Control::HighlightsHue,
            Control::HighlightsSaturation,
            Control::HighlightsLuminance,
        ],
    ),
    (
        "Global",
        [
            Control::GlobalHue,
            Control::GlobalSaturation,
            Control::GlobalLuminance,
        ],
    ),
];

/// The tone curve's parametric region sliders, in the order the Mac lists them.
pub const PARAMETRIC_REGIONS: [Control; 4] = [
    Control::ParametricHighlights,
    Control::ParametricLights,
    Control::ParametricDarks,
    Control::ParametricShadows,
];

/// The split points between the parametric regions, shadows side first.
pub const PARAMETRIC_SPLITS: [Control; 3] = [
    Control::ParametricShadowSplit,
    Control::ParametricMidtoneSplit,
    Control::ParametricHighlightSplit,
];

impl Control {
    pub fn spec(self) -> &'static FieldSpec {
        ADJUSTMENT_SCHEMA
            .iter()
            .find(|spec| spec.name == self.name())
            .expect("Linux controls reference canonical schema fields")
    }

    pub fn step(self) -> f32 {
        if self == Self::PerspectiveRotate {
            return 0.1;
        }
        let (min, max) = self.spec().range;
        match max - min {
            span if span <= 10.0 => 0.01,
            span if span >= 5000.0 => 50.0,
            _ => 1.0,
        }
    }

    pub fn set(self, model: &mut AdjustmentModel, value: f32) -> Result<(), String> {
        let (min, max) = self.spec().range;
        if !value.is_finite() || !(min..=max).contains(&value) {
            return Err(format!("{} must be between {min} and {max}", self.label()));
        }
        self.assign(model, value);
        if matches!(self, Self::Temperature | Self::Tint) {
            model.temperature_seen = true;
            model.tint_seen = true;
            model.unresolved_auto_wb = false;
            model.wb_source = WbSource::Manual;
            model.wb_sample_x = 0.0;
            model.wb_sample_y = 0.0;
            model.wb_algorithm_version = 0.0;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_has_a_schema_field_and_an_xmp_key() {
        for control in Control::ALL {
            let (min, max) = control.spec().range;
            assert!(min < max, "{}", control.name());
            assert!(!control.xmp().is_empty(), "{}", control.name());
        }
    }

    #[test]
    fn the_hsl_bands_hold_each_hsl_control_once() {
        let banded: Vec<Control> = HSL_BANDS
            .iter()
            .flat_map(|(_, controls)| *controls)
            .collect();
        let hsl: Vec<Control> = Control::ALL
            .iter()
            .copied()
            .filter(|control| control.group() == Group::Hsl)
            .collect();
        assert_eq!(banded.len(), 24);
        assert!(hsl.iter().all(|control| banded.contains(control)));
        assert_eq!(hsl.len(), banded.len());
        assert_eq!(Control::HueRed.xmp(), "crs:HueAdjustmentRed");
        assert_eq!(
            Control::LuminanceMagenta.xmp(),
            "crs:LuminanceAdjustmentMagenta"
        );
    }

    #[test]
    fn the_grade_zones_use_crs_split_toning_for_shadows_and_highlights() {
        assert_eq!(GRADE_ZONES[0].1[0].xmp(), "crs:SplitToningShadowHue");
        assert_eq!(
            GRADE_ZONES[2].1[1].xmp(),
            "crs:SplitToningHighlightSaturation"
        );
        assert_eq!(Control::ShadowsHue.spec().range, (0.0, 360.0));
        assert_eq!(Control::GradeBlending.spec().default_f32, 100.0);
        let grade = Control::ALL
            .iter()
            .filter(|control| control.group() == Group::Grade)
            .count();
        assert_eq!(grade, 16);
    }

    #[test]
    fn the_tone_curve_controls_write_their_crs_keys() {
        assert_eq!(
            PARAMETRIC_REGIONS.map(Control::xmp),
            [
                "crs:ParametricHighlights",
                "crs:ParametricLights",
                "crs:ParametricDarks",
                "crs:ParametricShadows",
            ]
        );
        assert_eq!(
            PARAMETRIC_SPLITS.map(Control::xmp),
            [
                "crs:ParametricShadowSplit",
                "crs:ParametricMidtoneSplit",
                "crs:ParametricHighlightSplit",
            ]
        );
        assert!(PARAMETRIC_REGIONS
            .iter()
            .chain(&PARAMETRIC_SPLITS)
            .all(|control| control.group() == Group::Curve && control.step() == 1.0));
        assert_eq!(
            PARAMETRIC_SPLITS.map(|control| control.spec().default_f32),
            [25.0, 50.0, 75.0]
        );
        let mut model = AdjustmentModel::default();
        Control::ParametricDarks.set(&mut model, -30.0).unwrap();
        Control::ParametricMidtoneSplit
            .set(&mut model, 55.0)
            .unwrap();
        assert_eq!(
            (model.parametric_darks, model.parametric_midtone_split),
            (-30.0, 55.0)
        );
    }

    #[test]
    fn the_geometry_controls_are_the_seven_perspective_keys() {
        let geometry: Vec<(&str, f32, f32)> = Control::ALL
            .iter()
            .filter(|control| control.group() == Group::Geometry)
            .map(|control| (control.xmp(), control.spec().default_f32, control.step()))
            .collect();
        assert_eq!(
            geometry,
            [
                ("crs:PerspectiveVertical", 0.0, 1.0),
                ("crs:PerspectiveHorizontal", 0.0, 1.0),
                ("crs:PerspectiveRotate", 0.0, 0.1),
                ("crs:PerspectiveScale", 100.0, 1.0),
                ("crs:PerspectiveAspect", 0.0, 1.0),
                ("crs:PerspectiveX", 0.0, 1.0),
                ("crs:PerspectiveY", 0.0, 1.0),
            ]
        );
    }

    #[test]
    fn an_hsl_slider_writes_its_own_field() {
        let mut model = AdjustmentModel::default();
        Control::SaturationAqua.set(&mut model, -40.0).unwrap();
        assert_eq!(model.saturation_adjustment_aqua, -40.0);
        assert_eq!(model.saturation_adjustment_blue, 0.0);
        assert!(Control::HueBlue.set(&mut model, 101.0).is_err());
    }
}
