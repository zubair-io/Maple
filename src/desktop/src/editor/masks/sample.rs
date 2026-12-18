//! The colour range eyedropper, as the Mac's `MaskRangePicker`: a click on the photo
//! centres the selected layer's range on the colour under it, as one undo step. A layer
//! with no range gets the core's band first, so the pick alone turns the range on.
use gpui::{div, prelude::*, px, AnyElement, Context, Pixels, Point};
use raw_core::{
    stages::{
        color_curve_sample::display_point_to_sensor,
        mask_range_sample::{sample_mask_range, RangeSample, RangeSampleError, RangeSeed},
    },
    types::{adjustment::AdjustmentModel, SKIN_TONE_RANGE},
};

use crate::{
    app::Browser,
    editor::{
        panel::slider_inset,
        white_balance::{uncropped, upright, within, Pick, STACK},
        Editor, Event,
    },
    theme::space,
};

pub struct Sampled {
    request: u64,
    started: AdjustmentModel,
    layer: usize,
    result: Result<RangeSample, RangeSampleError>,
}

fn refusal(error: &RangeSampleError) -> String {
    match error {
        RangeSampleError::OutsideImage => "Pick a colour inside the photo.".to_owned(),
        RangeSampleError::Neutral => {
            "That area has no colour to select. Pick a coloured area.".to_owned()
        }
        RangeSampleError::TooDark => "That area is too dark. Pick a brighter area.".to_owned(),
        RangeSampleError::Develop(error) => format!("Colour range: {error}"),
    }
}

fn seeded(model: &AdjustmentModel, layer: usize, sample: &RangeSample) -> AdjustmentModel {
    let mut sampled = model.clone();
    if let Some(layer) = sampled.local_adjustments.get_mut(layer) {
        let range = layer.range.unwrap_or(SKIN_TONE_RANGE);
        layer.range = Some(range.with_seed(&RangeSeed::from_sample(sample)));
    }
    sampled
}

impl Editor {
    pub fn range_pick(&self) -> Pick {
        self.masks.pick
    }

    pub fn toggle_range_pick(&mut self) {
        let ready = self.white_balance_tools() && self.selected_mask().is_some();
        self.picker.state = Pick::Off;
        self.masks.pick = match self.masks.pick {
            Pick::Off if ready => Pick::Armed,
            _ => Pick::Off,
        };
    }

    /// Takes a click on the canvas while the range eyedropper is armed. True when it was.
    pub fn range_pick_at(&mut self, position: Point<Pixels>) -> bool {
        if self.masks.pick != Pick::Armed {
            return self.masks.pick == Pick::Sampling;
        }
        let Some(layer) = self.masks.selected else {
            self.masks.pick = Pick::Off;
            return false;
        };
        let at = self.picker.frame.and_then(|frame| within(frame, position));
        let source = self.session().and_then(|session| {
            Some((session.source.raw.clone()?, session.document.model.clone()))
        });
        let at = at
            .zip(source.as_ref())
            .and_then(|(at, (raw, model))| uncropped(upright(raw), model, at));
        let (Some(at), Some((raw, started)), Some(send)) = (at, source, self.events.clone()) else {
            self.error = Some(refusal(&RangeSampleError::OutsideImage).into());
            return true;
        };
        self.masks.pick_request += 1;
        let request = self.masks.pick_request;
        let spawned = std::thread::Builder::new()
            .name("editor-mask-range".into())
            .stack_size(STACK)
            .spawn(move || {
                // The sampler reads the sensor as the camera held it.
                let (across, down) = display_point_to_sensor(raw.orientation, at.0, at.1);
                let result = sample_mask_range(&raw, &started, across, down);
                let _ = send.unbounded_send(Event::RangeSampled(Box::new(Sampled {
                    request,
                    started,
                    layer,
                    result,
                })));
            });
        match spawned {
            Ok(_) => {
                self.masks.pick = Pick::Sampling;
                self.error = None;
            }
            Err(error) => self.error = Some(format!("Colour range: {error}").into()),
        }
        true
    }

    /// Applies a finished sample, unless the pick was cancelled or the photo edited
    /// while it ran. A surface with no colour leaves the eyedropper armed.
    pub fn adopt_range_sample(&mut self, sampled: Sampled) {
        if self.masks.pick != Pick::Sampling || sampled.request != self.masks.pick_request {
            return;
        }
        let unchanged = self
            .session()
            .is_some_and(|session| session.document.model == sampled.started);
        match sampled.result {
            Ok(_) if !unchanged => {
                self.masks.pick = Pick::Armed;
                self.error =
                    Some("The photo changed while sampling. Pick the colour again.".into());
            }
            Ok(sample) => {
                self.masks.pick = Pick::Off;
                self.replace_model(seeded(&sampled.started, sampled.layer, &sample));
            }
            Err(error) => {
                self.masks.pick = Pick::Armed;
                self.error = Some(refusal(&error).into());
            }
        }
    }
}

impl Browser {
    pub(super) fn mask_range_sampler(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.editor.as_ref().filter(|it| it.white_balance_tools())?;
        let theme = &self.theme;
        let label = match state.range_pick() {
            Pick::Off => "Sample from photo",
            Pick::Armed => "Cancel sampling",
            Pick::Sampling => "Sampling colour…",
        };
        let button = self
            .mask_button("editor-mask-range-sample", label)
            .when(state.range_pick() != Pick::Off, |button| {
                button.bg(theme.float)
            })
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(editor) = this.editor.as_mut() {
                    editor.toggle_range_pick();
                    cx.notify();
                }
            }));
        Some(
            div()
                .px(px(slider_inset()))
                .pb(px(space(1)))
                .flex()
                .child(button)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::masks::Shape;
    use raw_core::types::RangeRefinement;

    const SAMPLE: RangeSample = RangeSample {
        hue_deg: 140.0,
        chroma: 0.2,
        l: 0.5,
    };

    #[test]
    fn a_sample_turns_the_range_on_and_keeps_a_layers_own_width_and_feather() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = crate::editor::curve::tests::editor(&folder);
        editor.open_masks();
        editor.add_mask(Shape::Radial);
        let started = editor.session().unwrap().document.model.clone();

        let sampled = seeded(&started, 0, &SAMPLE);
        let seed = RangeSeed::from_sample(&SAMPLE);
        assert_eq!(
            sampled.local_adjustments[0].range,
            Some(SKIN_TONE_RANGE.with_seed(&seed))
        );

        let wide = RangeRefinement::Color {
            hue_deg: 10.0,
            hue_half_width_deg: 77.0,
            chroma_min: 0.0,
            l_min: 0.0,
            l_max: 1.0,
            feather: 0.9,
        };
        let mut ranged = started.clone();
        ranged.local_adjustments[0].range = Some(wide);
        let Some(RangeRefinement::Color {
            hue_deg,
            hue_half_width_deg,
            feather,
            ..
        }) = seeded(&ranged, 0, &SAMPLE).local_adjustments[0].range
        else {
            panic!("no range");
        };
        assert_eq!((hue_deg, hue_half_width_deg, feather), (140.0, 77.0, 0.9));
    }

    #[test]
    fn a_late_or_refused_sample_changes_nothing_and_a_good_one_is_one_undo_step() {
        let folder = tempfile::tempdir().unwrap();
        let mut editor = crate::editor::curve::tests::editor(&folder);
        editor.open_masks();
        editor.add_mask(Shape::Radial);
        let started = editor.session().unwrap().document.model.clone();
        let answer = |request, result| Sampled {
            request,
            started: started.clone(),
            layer: 0,
            result,
        };

        editor.masks.pick = Pick::Sampling;
        editor.masks.pick_request = 2;
        editor.adopt_range_sample(answer(1, Ok(SAMPLE)));
        assert_eq!(editor.mask_ranged(), Some(false));
        assert_eq!(editor.range_pick(), Pick::Sampling);

        editor.adopt_range_sample(answer(2, Err(RangeSampleError::Neutral)));
        assert_eq!(editor.mask_ranged(), Some(false));
        assert_eq!(editor.range_pick(), Pick::Armed);
        assert!(editor.error.is_some());

        editor.masks.pick = Pick::Sampling;
        editor.adopt_range_sample(answer(2, Ok(SAMPLE)));
        assert_eq!(editor.mask_ranged(), Some(true));
        assert_eq!(editor.range_pick(), Pick::Off);
        assert!(editor.undo());
        assert_eq!(editor.mask_ranged(), Some(false));
    }
}
