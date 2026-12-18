//! Copy, paste and sync of adjustment groups, as the Mac's `AdjustmentGroupMerge` and
//! `AdjustmentTransfer`: whole groups move from one photo's settings onto another's,
//! neutral values included, and what a group does not carry stays the target's own.
use std::collections::BTreeSet;

use maple_sidecar::{controls::Control, white_balance::WhiteBalance, SidecarStore};
use raw_core::{
    stages::imported_auto_wb,
    types::adjustment::{schema::AdjustmentGroup, AdjustmentModel, WbScaleVersion},
};

use crate::{
    editor::canvas::Source,
    library::{MediaKind, Photo},
};

macro_rules! transferable {
    ($($field:ident),+ $(,)?) => {
        #[cfg(test)]
        const FIELDS: &[&str] = &[$(stringify!($field)),+];

        fn copy(name: &str, from: &AdjustmentModel, to: &mut AdjustmentModel) {
            match name {
                $(stringify!($field) => to.$field.clone_from(&from.$field),)+
                _ => {}
            }
        }

        fn shown(name: &str, model: &AdjustmentModel) -> Option<String> {
            match name {
                $(stringify!($field) => Some(format!("{:?}", model.$field)),)+
                _ => None,
            }
        }
    };
}

transferable!(
    temperature,
    tint,
    temperature_seen,
    tint_seen,
    wb_method,
    wb_scale_version,
    wb_source,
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
    auto_exposure,
    tone_curve_mode,
    tone_curve_luma,
    tone_curve_red,
    tone_curve_green,
    tone_curve_blue,
    display_tone_curve_luma,
    display_tone_curve_red,
    display_tone_curve_green,
    display_tone_curve_blue,
    vibrance,
    saturation,
    richness,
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
    color_grade_blending,
    color_grade_shadow_edge,
    color_grade_highlight_edge,
    color_curve_hue_vs_hue,
    color_curve_hue_vs_sat,
    color_curve_hue_vs_luma,
    color_curve_luma_vs_sat,
    color_curve_sat_vs_sat,
    color_curve_sat_vs_luma,
    highlight_recovery,
    look,
    profile,
    clarity,
    texture,
    dehaze,
    sharpen_amount,
    sharpen_radius,
    sharpen_detail,
    sharpen_masking,
    capture_sharpening_amount,
    capture_sharpening_sigma,
    nr_luminance,
    nr_color,
    chroma_prefilter,
    hot_pixel_suppression,
    deep_denoise,
    lens_profile_enable,
    lens_correction_distortion,
    lens_correction_ca,
    lens_correction_vignetting,
    demosaic,
    auto_lateral_ca,
    defringe_purple_amount,
    defringe_purple_hue_lo,
    defringe_purple_hue_hi,
    defringe_green_amount,
    defringe_green_hue_lo,
    defringe_green_hue_hi,
    vignette_amount,
    vignette_feather,
    grain_amount,
    grain_size,
    grain_roughness,
    film_look,
    film_strength,
    film_grain,
    crop,
    perspective_vertical,
    perspective_horizontal,
    perspective_rotate,
    perspective_scale,
    perspective_aspect,
    perspective_x,
    perspective_y,
);

pub(crate) type Groups = BTreeSet<&'static str>;

pub(crate) fn every_group() -> Groups {
    AdjustmentGroup::ALL
        .iter()
        .map(|group| group.id())
        .collect()
}

fn chosen(groups: &Groups) -> impl Iterator<Item = AdjustmentGroup> + '_ {
    AdjustmentGroup::ALL
        .iter()
        .copied()
        .filter(|group| groups.contains(group.id()))
}

/// `target` with the chosen groups taken from `source`. A pasted white balance drops
/// the sample point and the unresolved import state, which describe the source photo.
pub(crate) fn merged(
    target: &AdjustmentModel,
    source: &AdjustmentModel,
    groups: &Groups,
) -> AdjustmentModel {
    let mut merged = target.clone();
    for group in chosen(groups) {
        for name in group.fields() {
            copy(name, source, &mut merged);
        }
        if group == AdjustmentGroup::WhiteBalance {
            merged.unresolved_auto_wb = source.unresolved_auto_wb;
            merged.wb_sample_x = 0.0;
            merged.wb_sample_y = 0.0;
            merged.wb_algorithm_version = 0.0;
        }
    }
    merged
}

/// A camera's white balance as its sliders read: for the photo as shot, and as edited.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Baseline {
    pub as_shot: (f32, f32),
    pub edited: (f32, f32),
}

const NO_BASELINE: &str =
    "Cannot read camera as-shot white balance. Use absolute white balance or retry this photo.";

fn reference(photo: &Photo) -> Result<WhiteBalance, String> {
    if photo.kind != MediaKind::Raw {
        return Err(NO_BASELINE.into());
    }
    let source = Source::open(photo)?;
    let raw = source.raw.as_ref().ok_or(NO_BASELINE)?;
    WhiteBalance::from_raw(raw)
}

pub(crate) fn baseline(photo: &Photo, model: &AdjustmentModel) -> Result<Baseline, String> {
    if photo.kind != MediaKind::Raw {
        return Err(NO_BASELINE.into());
    }
    let source = Source::open(photo)?;
    let raw = source.raw.as_ref().ok_or(NO_BASELINE)?;
    let reference = WhiteBalance::from_raw(raw)?;
    // An imported Auto has no numbers yet; as-shot would read as no correction at all.
    let never = std::sync::atomic::AtomicBool::new(false);
    let edited = imported_auto_wb::resolve(raw, model, raw_core::CancelToken::new(&never))
        .map_err(|error| error.to_string())?;
    let read = Baseline {
        as_shot: reference.values(&AdjustmentModel::default()),
        edited: reference.values(&edited),
    };
    let finite = |(temperature, tint): (f32, f32)| temperature.is_finite() && tint.is_finite();
    (finite(read.as_shot) && finite(read.edited))
        .then_some(read)
        .ok_or_else(|| NO_BASELINE.into())
}

/// What the paste sheet settled: the copied settings, the groups to move, and, for a
/// relative white balance, the source camera's reading.
#[derive(Clone)]
pub(crate) struct Request {
    pub source: AdjustmentModel,
    pub groups: Groups,
    pub relative: Option<Baseline>,
}

impl Request {
    fn white_balance(&self) -> bool {
        self.groups.contains(AdjustmentGroup::WhiteBalance.id())
    }

    /// `before` with the request applied, for `photo`.
    pub(crate) fn applied(
        &self,
        photo: &Photo,
        before: &AdjustmentModel,
    ) -> Result<AdjustmentModel, String> {
        let after = merged(before, &self.source, &self.groups);
        let Some(source) = self.relative.filter(|_| self.white_balance()) else {
            return Ok(after);
        };
        if self.source.wb_scale_version != WbScaleVersion::V5 {
            return Err(
                "Relative white balance requires a current-scale source. Reapply its white balance first."
                    .into(),
            );
        }
        let reference = reference(photo)?;
        let (temperature, tint) = reference.values(&AdjustmentModel::default());
        let clamped = |control: Control, value: f32| {
            let (low, high) = control.spec().range;
            value.clamp(low, high)
        };
        let mut after = after;
        after.temperature_seen = false;
        after.tint_seen = false;
        after.unresolved_auto_wb = false;
        reference.edit(
            &mut after,
            Control::Temperature,
            clamped(
                Control::Temperature,
                temperature + source.edited.0 - source.as_shot.0,
            ),
        )?;
        reference.edit(
            &mut after,
            Control::Tint,
            clamped(Control::Tint, tint + source.edited.1 - source.as_shot.1),
        )?;
        Ok(after)
    }
}

/// What a photo's sidecar holds now.
pub(crate) fn saved(photo: &Photo) -> Result<AdjustmentModel, String> {
    let sidecar = photo
        .sidecar_target()
        .ok_or("This photo has no place for a sidecar")?;
    SidecarStore::open_sidecar(sidecar)
        .map(|(_, document)| document.model)
        .map_err(|error| error.to_string())
}

/// Applies the request to one photo's sidecar. The chosen groups land on whatever the
/// sidecar holds at that moment, so an edit to another group made meanwhile is kept.
pub(crate) fn paste(photo: &Photo, request: &Request) -> Result<(), String> {
    let sidecar = photo
        .sidecar_target()
        .ok_or("This photo has no place for a sidecar")?;
    let (mut store, mut document) =
        SidecarStore::open_sidecar(sidecar).map_err(|error| error.to_string())?;
    document.model = request.applied(photo, &document.model)?;
    store
        .save(&document)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// One setting a paste would change, as the sheet lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Difference {
    pub label: String,
    pub before: String,
    pub after: String,
}

fn label(field: &str) -> String {
    field
        .split('_')
        .map(|word| match word {
            "wb" => "White balance".to_owned(),
            "nr" => "Noise reduction".to_owned(),
            "ca" => "CA".to_owned(),
            word => {
                let mut letters = word.chars();
                letters
                    .next()
                    .map(|first| first.to_uppercase().chain(letters).collect())
                    .unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn as_shot(model: &AdjustmentModel) -> bool {
    !model.temperature_seen && !model.tint_seen
}

/// The settings of `group` that differ between `before` and `after`, in the group's order.
pub(crate) fn differences(
    group: AdjustmentGroup,
    before: &AdjustmentModel,
    after: &AdjustmentModel,
) -> Vec<Difference> {
    let value = |name: &str, model: &AdjustmentModel| {
        if matches!(name, "temperature" | "tint") && as_shot(model) {
            return Some("As Shot".to_owned());
        }
        shown(name, model)
    };
    group
        .fields()
        .iter()
        .filter(|name| !matches!(**name, "temperature_seen" | "tint_seen"))
        .filter_map(|name| {
            let (old, new) = (value(name, before)?, value(name, after)?);
            (old != new).then(|| Difference {
                label: label(name),
                before: old,
                after: new,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(group: AdjustmentGroup) -> Groups {
        [group.id()].into_iter().collect()
    }

    #[test]
    fn every_group_field_is_carried() {
        let grouped: Vec<&str> = AdjustmentGroup::ALL
            .iter()
            .flat_map(|group| group.fields().iter().copied())
            .collect();
        assert_eq!(grouped, FIELDS);
    }

    #[test]
    fn a_group_moves_whole_and_the_rest_stays() {
        let source = AdjustmentModel {
            exposure: 0.0,
            contrast: 20.0,
            vibrance: 30.0,
            ..AdjustmentModel::default()
        };
        let target = AdjustmentModel {
            exposure: 1.5,
            vibrance: -10.0,
            clarity: 12.0,
            ..AdjustmentModel::default()
        };
        let pasted = merged(&target, &source, &only(AdjustmentGroup::Tone));
        assert_eq!(pasted.exposure, 0.0, "a neutral value is pasted too");
        assert_eq!(pasted.contrast, 20.0);
        assert_eq!(pasted.vibrance, -10.0);
        assert_eq!(pasted.clarity, 12.0);
        assert_eq!(merged(&target, &source, &Groups::new()), target);
        assert_eq!(
            merged(&target, &source, &every_group()).vibrance,
            source.vibrance
        );
    }

    #[test]
    fn a_pasted_white_balance_carries_whether_it_was_authored() {
        let authored = AdjustmentModel {
            temperature: 4200.0,
            tint: 12.0,
            temperature_seen: true,
            tint_seen: true,
            wb_sample_x: 0.4,
            ..AdjustmentModel::default()
        };
        let groups = only(AdjustmentGroup::WhiteBalance);
        let pasted = merged(&AdjustmentModel::default(), &authored, &groups);
        assert!(pasted.temperature_seen && pasted.tint_seen);
        assert_eq!((pasted.temperature, pasted.wb_sample_x), (4200.0, 0.0));
        let back = merged(&pasted, &AdjustmentModel::default(), &groups);
        assert!(as_shot(&back), "pasting As Shot returns the camera's own");
    }

    #[test]
    fn the_sheet_lists_only_what_changes() {
        let before = AdjustmentModel::default();
        let after = AdjustmentModel {
            exposure: 1.25,
            nr_luminance: 30.0,
            temperature: 5000.0,
            temperature_seen: true,
            tint_seen: true,
            ..AdjustmentModel::default()
        };
        assert_eq!(
            differences(AdjustmentGroup::Tone, &before, &after),
            [Difference {
                label: "Exposure".into(),
                before: "0.0".into(),
                after: "1.25".into(),
            }]
        );
        let detail = differences(AdjustmentGroup::Detail, &before, &after);
        assert_eq!(detail[0].label, "Noise reduction Luminance");
        let white = differences(AdjustmentGroup::WhiteBalance, &before, &after);
        assert_eq!(
            (white[0].before.as_str(), white[0].after.as_str()),
            ("As Shot", "5000.0")
        );
        assert!(differences(AdjustmentGroup::Effects, &before, &after).is_empty());
    }
}
