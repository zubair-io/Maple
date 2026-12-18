//! The colour range of a mask layer, as the Mac's `MaskRangeSection`: the layer reaches
//! only the pixels whose hue, chroma and lightness fall in a band. `sample` seeds the
//! band from a colour picked in the photo.
use gpui::{div, prelude::*, px, AnyElement, Context};
use raw_core::types::{LocalAdjustment, RangeRefinement, SKIN_TONE_RANGE};

use super::{Slide, Spec};
use crate::{
    app::Browser,
    editor::{panel::slider_inset, Editor},
    theme::space,
};

const LABEL_SIZE: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RangeField {
    Hue,
    HueWidth,
    ChromaMin,
    LightnessMin,
    LightnessMax,
    Feather,
}

/// The stored hue is atan2's (-180, 180]; the slider reads 0 to 360.
fn shown_hue(stored: f32) -> f32 {
    stored.rem_euclid(360.0)
}

fn stored_hue(shown: f32) -> f32 {
    if shown > 180.0 {
        shown - 360.0
    } else {
        shown
    }
}

impl RangeField {
    pub const ALL: [Self; 6] = [
        Self::Hue,
        Self::HueWidth,
        Self::ChromaMin,
        Self::LightnessMin,
        Self::LightnessMax,
        Self::Feather,
    ];

    pub fn spec(self) -> Spec {
        let (label, min, max, step) = match self {
            Self::Hue => ("Hue centre", 0.0, 360.0, 1.0),
            Self::HueWidth => ("Hue width", 1.0, 90.0, 1.0),
            Self::ChromaMin => ("Chroma min", 0.0, 0.3, 0.01),
            Self::LightnessMin => ("Lightness min", 0.0, 1.0, 0.01),
            Self::LightnessMax => ("Lightness max", 0.0, 1.0, 0.01),
            Self::Feather => ("Range feather", 0.0, 1.0, 0.01),
        };
        Spec {
            label,
            min,
            max,
            step,
            default: self.of(&SKIN_TONE_RANGE),
        }
    }

    fn of(self, range: &RangeRefinement) -> f32 {
        let RangeRefinement::Color {
            hue_deg,
            hue_half_width_deg,
            chroma_min,
            l_min,
            l_max,
            feather,
        } = *range;
        match self {
            Self::Hue => shown_hue(hue_deg),
            Self::HueWidth => hue_half_width_deg,
            Self::ChromaMin => chroma_min,
            Self::LightnessMin => l_min,
            Self::LightnessMax => l_max,
            Self::Feather => feather,
        }
    }

    /// The lightness window never turns inside out: each end stops at the other.
    fn put(self, range: &mut RangeRefinement, value: f32) {
        let RangeRefinement::Color {
            hue_deg,
            hue_half_width_deg,
            chroma_min,
            l_min,
            l_max,
            feather,
        } = range;
        match self {
            Self::Hue => *hue_deg = stored_hue(value),
            Self::HueWidth => *hue_half_width_deg = value,
            Self::ChromaMin => *chroma_min = value,
            Self::LightnessMin => *l_min = value.min(*l_max),
            Self::LightnessMax => *l_max = value.max(*l_min),
            Self::Feather => *feather = value,
        }
    }
}

pub(super) fn value(layer: &LocalAdjustment, field: RangeField) -> Option<f32> {
    layer.range.as_ref().map(|range| field.of(range))
}

pub(super) fn set(layer: &mut LocalAdjustment, field: RangeField, value: f32) {
    if let Some(range) = layer.range.as_mut() {
        field.put(range, value);
    }
}

impl Editor {
    pub fn mask_ranged(&self) -> Option<bool> {
        Some(self.selected_mask()?.1.range.is_some())
    }

    /// One undo step. A range starts on the core's own band.
    pub fn set_mask_ranged(&mut self, ranged: bool) {
        let Some(index) = self.masks.selected else {
            return;
        };
        self.edit_masks(|layers| {
            if let Some(layer) = layers.get_mut(index) {
                layer.range = match (ranged, layer.range) {
                    (true, None) => Some(SKIN_TONE_RANGE),
                    (true, kept) => kept,
                    (false, _) => None,
                };
            }
        });
        self.save();
    }
}

impl Browser {
    pub(super) fn mask_range_rows(&self, ranged: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = &self.theme;
        let Some(state) = self.editor.as_ref() else {
            return Vec::new();
        };
        let choices = [(false, "Off"), (true, "On")].map(|(choice, name)| {
            self.chip(
                format!("editor-mask-range-{name}"),
                name,
                format!("Colour range {name}"),
                (choice == ranged, false),
                (theme.active, LABEL_SIZE),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.set_mask_ranged(choice);
                    cx.notify();
                }
            }))
        });
        let toggle = div()
            .mt(px(space(1)))
            .border_t_1()
            .border_color(theme.line)
            .px(px(slider_inset()))
            .py(px(space(1)))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(LABEL_SIZE))
                    .text_color(theme.ink_muted)
                    .child("Colour range"),
            )
            .child(
                div()
                    .w(px(148.0))
                    .flex()
                    .gap(px(space(0)))
                    .children(choices),
            )
            .into_any_element();
        let sampler = self.mask_range_sampler(cx);
        let sliders = RangeField::ALL.into_iter().filter_map(|field| {
            let slide = Slide::Range(field);
            Some(self.mask_slider(slide, state.mask_value(slide)?, cx))
        });
        std::iter::once(toggle)
            .chain(sampler)
            .chain(sliders)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::masks::Shape;

    #[test]
    fn the_hue_reads_around_the_wheel_and_is_kept_as_the_core_keeps_it() {
        assert_eq!(shown_hue(-90.0), 270.0);
        assert_eq!(stored_hue(270.0), -90.0);
        assert_eq!(stored_hue(180.0), 180.0);
        assert_eq!(RangeField::Hue.spec().default, 55.0);
    }

    #[test]
    fn a_range_starts_on_the_core_band_and_its_lightness_window_stays_in_order() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = crate::editor::curve::tests::editor(&folder);
        editor.open_masks();
        editor.add_mask(Shape::Radial);
        assert_eq!(editor.mask_ranged(), Some(false));
        assert_eq!(editor.mask_value(Slide::Range(RangeField::Hue)), None);

        editor.set_mask_ranged(true);
        assert_eq!(editor.mask_layers()[0].range, Some(SKIN_TONE_RANGE));
        editor.set_mask(Slide::Range(RangeField::Hue), 300.0);
        editor.set_mask(Slide::Range(RangeField::LightnessMin), 0.99);
        editor.end_mask_slide();
        let Some(RangeRefinement::Color {
            hue_deg,
            l_min,
            l_max,
            ..
        }) = editor.mask_layers()[0].range
        else {
            panic!("no range");
        };
        assert_eq!((hue_deg, l_min, l_max), (-60.0, 0.95, 0.95));

        editor.set_mask_ranged(false);
        assert_eq!(editor.mask_layers()[0].range, None);
        assert!(editor.undo());
        assert_eq!(editor.mask_ranged(), Some(true));
    }
}
