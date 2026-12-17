//! The header's Auto: raw-core's one-shot recommendation for exposure, the five tone
//! sliders and white balance, applied as one undo step, as the Mac's `applyAuto` does.
use maple_sidecar::controls::Control;
use raw_core::{
    stages::{
        auto_adjustments::{compute_auto_adjustments, AutoAdjustments},
        imported_auto_wb::apply_pair,
        white_balance_sample::WB_ALGORITHM_VERSION,
    },
    types::adjustment::{AdjustmentModel, AutoExposureMode, WbSource},
};

use super::{snap, Editor, Event};

/// The develop chain recurses deeply; the Apple FFI runs this on the same stack size.
const STACK: usize = 16 * 1024 * 1024;

pub struct Outcome {
    started: AdjustmentModel,
    /// The white balance menu's Auto keeps the tone sliders as they are.
    white_balance_only: bool,
    result: Result<AutoAdjustments, String>,
}

impl Editor {
    /// Auto reads the sensor data, so rasters have none, as on the Mac.
    pub fn auto_available(&self) -> bool {
        !self.auto_running
            && self
                .session()
                .is_some_and(|session| session.source.raw.is_some())
    }

    pub fn start_auto(&mut self) {
        self.start_auto_for(false);
    }

    pub fn start_auto_white_balance(&mut self) {
        self.start_auto_for(true);
    }

    fn start_auto_for(&mut self, white_balance_only: bool) {
        let Some(send) = self.events.clone().filter(|_| self.auto_available()) else {
            return;
        };
        let Some(session) = self.session() else {
            return;
        };
        let Some(raw) = session.source.raw.clone() else {
            return;
        };
        let started = session.document.model.clone();
        let spawned = std::thread::Builder::new()
            .name("editor-auto".into())
            .stack_size(STACK)
            .spawn(move || {
                let result =
                    compute_auto_adjustments(&raw, &started).map_err(|error| error.to_string());
                let _ = send.unbounded_send(Event::Auto(Box::new(Outcome {
                    started,
                    white_balance_only,
                    result,
                })));
            });
        match spawned {
            Ok(_) => self.auto_running = true,
            Err(error) => self.error = Some(format!("Auto: {error}").into()),
        }
    }

    /// Applies a finished analysis, unless the photo was edited while it ran.
    pub fn adopt_auto(&mut self, outcome: Outcome) {
        self.auto_running = false;
        let recommended = match outcome.result {
            Ok(recommended) => recommended,
            Err(error) => {
                self.error = Some(format!("Auto: {error}").into());
                return;
            }
        };
        let Some(session) = self.session_mut() else {
            return;
        };
        if session.document.model != outcome.started {
            return;
        }
        let applied = applied(
            &session.document.model,
            &recommended,
            outcome.white_balance_only,
        );
        let Some(model) = applied else {
            return;
        };
        if model == session.document.model {
            return;
        }
        session.history.commit(&session.document);
        session.document.model = model;
        self.generation += 1;
        self.request();
        self.save();
    }
}

/// The model with the recommendation in it; `None` when raw-core returned a non-number.
fn applied(
    model: &AdjustmentModel,
    recommended: &AutoAdjustments,
    white_balance_only: bool,
) -> Option<AdjustmentModel> {
    let tone = [
        (Control::Exposure, recommended.exposure),
        (Control::Contrast, recommended.contrast),
        (Control::Highlights, recommended.highlights),
        (Control::Shadows, recommended.shadows),
        (Control::Whites, recommended.whites),
        (Control::Blacks, recommended.blacks),
    ];
    let white_balance = (
        snap(Control::Temperature, recommended.temperature),
        snap(Control::Tint, recommended.tint),
    );
    let finite = tone.iter().all(|(_, value)| value.is_finite())
        && recommended.temperature.is_finite()
        && recommended.tint.is_finite();
    if !finite {
        return None;
    }
    let mut model = model.clone();
    if !white_balance_only {
        for (control, value) in tone {
            control.set(&mut model, snap(control, value)).ok()?;
        }
        // The exposure recommendation replaces the scene anchor rather than adding to it.
        model.auto_exposure = AutoExposureMode::Off;
    }
    apply_pair(&mut model, white_balance);
    model.wb_source = WbSource::Auto;
    model.wb_sample_x = 0.0;
    model.wb_sample_y = 0.0;
    model.wb_algorithm_version = WB_ALGORITHM_VERSION as f32;
    Some(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recommendation() -> AutoAdjustments {
        AutoAdjustments {
            exposure: 0.734,
            temperature: 5400.4,
            tint: 7.6,
            contrast: 12.2,
            highlights: -40.0,
            shadows: 30.0,
            whites: 9.0,
            blacks: -6.0,
        }
    }

    #[test]
    fn auto_sets_tone_and_white_balance_and_drops_the_scene_anchor() {
        let model = applied(&AdjustmentModel::default(), &recommendation(), false).unwrap();
        assert!((model.exposure - 0.73).abs() < 1e-4, "{}", model.exposure);
        assert_eq!(model.contrast, 12.0);
        assert_eq!(model.highlights, -40.0);
        assert_eq!(model.auto_exposure, AutoExposureMode::Off);
        assert_eq!(model.temperature, snap(Control::Temperature, 5400.4));
        assert!(!model.unresolved_auto_wb);
        assert_eq!(model.wb_source, WbSource::Auto);
    }

    #[test]
    fn white_balance_auto_leaves_the_tone_sliders() {
        let edited = AdjustmentModel {
            contrast: 33.0,
            ..AdjustmentModel::default()
        };
        let model = applied(&edited, &recommendation(), true).unwrap();
        assert_eq!((model.exposure, model.contrast), (0.0, 33.0));
        assert_eq!(model.auto_exposure, edited.auto_exposure);
        assert_eq!(model.temperature, snap(Control::Temperature, 5400.4));
    }

    #[test]
    fn a_non_number_leaves_the_photo_alone() {
        let broken = AutoAdjustments {
            exposure: f32::NAN,
            ..recommendation()
        };
        assert!(applied(&AdjustmentModel::default(), &broken, false).is_none());
    }
}
