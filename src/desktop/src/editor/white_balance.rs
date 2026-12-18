//! The Color group's white balance tools, as the Mac's `WhiteBalanceControls`: the
//! named illuminants, the eyedropper that makes a clicked surface neutral, and a line
//! saying where the white balance came from. Each is one undo step.
use gpui::{
    accesskit::{Live, Role},
    div,
    prelude::*,
    px, AnyElement, Bounds, Context, CursorStyle, MouseButton, MouseDownEvent, Pixels, Point,
    SharedString,
};
use raw_core::{
    image::RawImage,
    stages::{
        color_curve_sample::display_point_to_sensor,
        crop::CropPresentation,
        perspective::{aspect_ratio, Perspective},
        white_balance_sample::{sample_white_balance, WbSample},
    },
    types::adjustment::{AdjustmentModel, WbScaleVersion, WbSource, WhiteBalancePreset},
};

use super::{panel::slider_inset, Editor, Event};
use crate::{
    app::{Browser, Mode},
    icons::icon,
    lens_store, overlays,
    theme::{editor, space},
};

/// The develop chain recurses deeply; the Apple FFI runs the sampler on the same stack size.
pub(super) const STACK: usize = 16 * 1024 * 1024;
const CHOICES: [WhiteBalancePreset; 8] = [
    WhiteBalancePreset::AsShot,
    WhiteBalancePreset::Auto,
    WhiteBalancePreset::Daylight,
    WhiteBalancePreset::Cloudy,
    WhiteBalancePreset::Shade,
    WhiteBalancePreset::Tungsten,
    WhiteBalancePreset::Fluorescent,
    WhiteBalancePreset::Flash,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    Off,
    /// The next click on the photo is the neutral surface.
    Armed,
    Sampling,
}

#[derive(Default)]
pub struct Picker {
    pub state: Pick,
    /// Where the photo was last drawn, in window points.
    pub frame: Option<Bounds<Pixels>>,
    /// Where the illuminant menu is open.
    menu: Option<Point<Pixels>>,
    /// Where the demosaic menu is open.
    pub(super) demosaic_menu: Option<Point<Pixels>>,
    pub(super) lens_menu: Option<Point<Pixels>>,
    pub(super) lens_import: Option<super::lens_import::Import>,
    /// Counts the samples asked for, so a cancelled one's late answer is told apart.
    request: u64,
}

pub struct Sampled {
    request: u64,
    started: AdjustmentModel,
    at: (f32, f32),
    result: Result<WbSample, String>,
}

fn as_shot(model: &AdjustmentModel) -> bool {
    !model.temperature_seen && !model.tint_seen && !model.unresolved_auto_wb
}

/// The illuminant the menu shows for `model`.
fn chosen(model: &AdjustmentModel) -> WhiteBalancePreset {
    if as_shot(model) {
        return WhiteBalancePreset::AsShot;
    }
    match model.wb_source {
        _ if model.unresolved_auto_wb => WhiteBalancePreset::Auto,
        WbSource::Auto => WhiteBalancePreset::Auto,
        WbSource::Preset => CHOICES
            .into_iter()
            .find(|preset| preset.pair() == Some((model.temperature, model.tint)))
            .unwrap_or(WhiteBalancePreset::Custom),
        _ => WhiteBalancePreset::Custom,
    }
}

fn authored(model: &AdjustmentModel, pair: (f32, f32), source: WbSource) -> AdjustmentModel {
    AdjustmentModel {
        temperature: pair.0,
        tint: pair.1,
        temperature_seen: true,
        tint_seen: true,
        unresolved_auto_wb: false,
        wb_scale_version: WbScaleVersion::V5,
        wb_source: source,
        wb_sample_x: 0.0,
        wb_sample_y: 0.0,
        wb_algorithm_version: 0.0,
        ..model.clone()
    }
}

/// `model` under a named illuminant or back at the camera's own; `None` for the
/// choices that are not a fixed pair.
fn with_preset(model: &AdjustmentModel, preset: WhiteBalancePreset) -> Option<AdjustmentModel> {
    if preset == WhiteBalancePreset::AsShot {
        let rest = AdjustmentModel::default();
        return Some(AdjustmentModel {
            temperature_seen: false,
            tint_seen: false,
            wb_source: WbSource::AsShot,
            ..authored(model, (rest.temperature, rest.tint), WbSource::AsShot)
        });
    }
    preset
        .pair()
        .map(|pair| authored(model, pair, WbSource::Preset))
}

fn with_sample(model: &AdjustmentModel, at: (f32, f32), sample: WbSample) -> AdjustmentModel {
    AdjustmentModel {
        wb_sample_x: at.0,
        wb_sample_y: at.1,
        wb_algorithm_version: sample.algorithm_version as f32,
        ..authored(model, (sample.temperature, sample.tint), WbSource::Sampled)
    }
}

fn provenance(model: &AdjustmentModel) -> String {
    let version = model.wb_algorithm_version;
    match model.wb_source {
        _ if as_shot(model) => "White balance: As Shot".to_owned(),
        WbSource::AsShot | WbSource::Manual => "White balance: Manual".to_owned(),
        WbSource::Preset => format!("White balance: {}", chosen(model).name()),
        WbSource::Auto if version > 0.0 => format!("White balance: Auto · version {version:.0}"),
        WbSource::Auto => "White balance: Auto".to_owned(),
        WbSource::Sampled if version > 0.0 => format!(
            "White balance: Sampled · ({:.3}, {:.3}) · version {version:.0}",
            model.wb_sample_x, model.wb_sample_y
        ),
        WbSource::Sampled => "White balance: Copied sample".to_owned(),
    }
}

/// Where `position` falls in `frame`, from its top left to its bottom right.
pub(super) fn within(frame: Bounds<Pixels>, position: Point<Pixels>) -> Option<(f32, f32)> {
    let across = f32::from(position.x - frame.origin.x) / f32::from(frame.size.width);
    let down = f32::from(position.y - frame.origin.y) / f32::from(frame.size.height);
    ((0.0..=1.0).contains(&across) && (0.0..=1.0).contains(&down)).then_some((across, down))
}

pub(super) fn upright(raw: &RawImage) -> (u32, u32) {
    if raw.orientation.swaps_wh() {
        (raw.height, raw.width)
    } else {
        (raw.width, raw.height)
    }
}

/// A point of the shown photo as the point of the whole, upright photo under it: back
/// through the crop and the perspective. None where the crop shows no photo.
pub(super) fn uncropped(
    (width, height): (u32, u32),
    model: &AdjustmentModel,
    at: (f32, f32),
) -> Option<(f32, f32)> {
    let (x, y) = CropPresentation::new(&model.crop, width, height)
        .inverse
        .project(at.0 * 2.0 - 1.0, at.1 * 2.0 - 1.0)?;
    let (x, y) = Perspective::from_model(model)
        .inverse_matrix(aspect_ratio(width, height))
        .project(x, y)?;
    let (x, y) = ((x + 1.0) * 0.5, (y + 1.0) * 0.5);
    ((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)).then_some((x, y))
}

impl Editor {
    /// The tools read the sensor data, so rasters have none, as on the Mac.
    pub fn white_balance_tools(&self) -> bool {
        self.session()
            .is_some_and(|session| session.source.raw.is_some())
    }

    pub(crate) fn replace_model(&mut self, model: AdjustmentModel) {
        let Some(session) = self.session_mut() else {
            return;
        };
        if model == session.document.model {
            return;
        }
        if model.lens_profile != session.document.model.lens_profile {
            lens_store::restore(lens_store::folder().as_deref(), &model.lens_profile);
        }
        session.history.commit(&session.document);
        session.document.model = model;
        self.generation += 1;
        self.request();
        self.save();
    }

    pub fn apply_white_balance_preset(&mut self, preset: WhiteBalancePreset) {
        self.picker.state = Pick::Off;
        if preset == WhiteBalancePreset::Auto {
            self.start_auto_white_balance();
            return;
        }
        let model = self
            .session()
            .and_then(|session| with_preset(&session.document.model, preset));
        if let Some(model) = model {
            self.replace_model(model);
        }
    }

    pub fn toggle_pick(&mut self) {
        self.masks.pick = Pick::Off;
        self.picker.state = match self.picker.state {
            Pick::Off if self.white_balance_tools() && !self.cropping() => Pick::Armed,
            Pick::Off => Pick::Off,
            Pick::Armed | Pick::Sampling => Pick::Off,
        };
    }

    /// Takes a click on the canvas while the eyedropper is armed. True when it was.
    pub fn pick_at(&mut self, position: Point<Pixels>) -> bool {
        if self.picker.state != Pick::Armed {
            return self.picker.state == Pick::Sampling;
        }
        let at = self.picker.frame.and_then(|frame| within(frame, position));
        let source = self.session().and_then(|session| {
            Some((session.source.raw.clone()?, session.document.model.clone()))
        });
        let at = at
            .zip(source.as_ref())
            .and_then(|(at, (raw, model))| uncropped(upright(raw), model, at));
        let (Some(at), Some((raw, started)), Some(send)) = (at, source, self.events.clone()) else {
            self.error = Some("Pick a neutral area inside the photo.".into());
            return true;
        };
        self.picker.request += 1;
        let request = self.picker.request;
        let spawned = std::thread::Builder::new()
            .name("editor-white-balance".into())
            .stack_size(STACK)
            .spawn(move || {
                // The sampler reads the sensor as the camera held it.
                let (across, down) = display_point_to_sensor(raw.orientation, at.0, at.1);
                let result = sample_white_balance(&raw, &started, across, down)
                    .map_err(|error| error.to_string());
                let _ = send.unbounded_send(Event::WhiteBalanceSampled(Box::new(Sampled {
                    request,
                    started,
                    at,
                    result,
                })));
            });
        match spawned {
            Ok(_) => {
                self.picker.state = Pick::Sampling;
                self.error = None;
            }
            Err(error) => self.error = Some(format!("White balance: {error}").into()),
        }
        true
    }

    /// Applies a finished sample, unless the pick was cancelled or the photo edited
    /// while it ran. A surface that cannot be neutral leaves the eyedropper armed.
    pub fn adopt_sample(&mut self, sampled: Sampled) {
        if self.picker.state != Pick::Sampling || sampled.request != self.picker.request {
            return;
        }
        let unchanged = self
            .session()
            .is_some_and(|session| session.document.model == sampled.started);
        match sampled.result {
            Ok(_) if !unchanged => {
                self.picker.state = Pick::Armed;
                self.error =
                    Some("The photo changed while sampling. Pick the neutral area again.".into());
            }
            Ok(sample) => {
                self.picker.state = Pick::Off;
                self.replace_model(with_sample(&sampled.started, sampled.at, sample));
            }
            Err(error) => {
                self.picker.state = Pick::Armed;
                self.error = Some(format!("White balance: {error}").into());
            }
        }
    }
}

impl Browser {
    /// Escape closes a panel menu or puts the eyedropper down. True when it did.
    pub(crate) fn stop_white_balance_pick(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(editor) = self.editor.as_mut().filter(|_| self.mode == Mode::Edit) else {
            return false;
        };
        let menu = editor
            .picker
            .menu
            .take()
            .or(editor.picker.demosaic_menu.take())
            .or(editor.picker.lens_menu.take());
        let busy =
            menu.is_some() || editor.picker.state != Pick::Off || editor.masks.pick != Pick::Off;
        editor.picker.state = Pick::Off;
        editor.masks.pick = Pick::Off;
        if busy {
            cx.notify();
        }
        busy
    }

    /// The pointer over the photo while the eyedropper is armed.
    pub(super) fn pick_cursor(&self) -> Option<CursorStyle> {
        self.editor
            .as_ref()
            .filter(|editor| editor.picker.state != Pick::Off || editor.masks.pick != Pick::Off)
            .map(|_| CursorStyle::Crosshair)
    }

    /// The row above Temperature: the illuminant menu, the eyedropper, and provenance.
    pub(super) fn white_balance_row(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.editor.as_ref().filter(|it| it.white_balance_tools())?;
        let model = &state.session()?.document.model;
        let theme = &self.theme;
        let armed = state.picker.state != Pick::Off;
        let free = !state.auto_running && !state.showing_original();
        let button = |id: &'static str, label: SharedString| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .min_h(px(editor("header_icon") + space(2)))
                .px(px(space(1)))
                .flex()
                .items_center()
                .gap(px(space(0) + 4.0))
                .rounded(px(crate::theme::radius("control")))
                .text_size(px(12.0))
                .when(!free, |button| button.opacity(0.4))
                .when(free, |button| {
                    button.cursor_pointer().hover(|style| style.bg(theme.line))
                })
        };
        let illuminant = button("editor-wb-preset", "White balance".into())
            .child(chosen(model).name())
            .child(icon("expand_more", 14.0, theme.ink_muted))
            .when(free, |button| {
                button.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.picker.menu = Some(event.position);
                            cx.notify();
                        }
                    }),
                )
            });
        let (pick, spoken) = if armed {
            ("Cancel pick", "Cancel pick")
        } else {
            ("Pick WB", "Pick white balance")
        };
        let eyedropper = button("editor-wb-eyedropper", spoken.into())
            .when(armed, |button| button.bg(theme.float))
            .child(icon("colorize", 14.0, theme.ink))
            .child(pick)
            .when(free, |button| {
                button.on_click(cx.listener(|this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.toggle_pick();
                        cx.notify();
                    }
                }))
            });
        Some(
            div()
                .px(px(slider_inset() - space(1)))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(illuminant)
                        .child(eyedropper),
                )
                .child(
                    div()
                        .id("editor-wb-provenance")
                        .role(Role::Status)
                        .aria_live(Live::Polite)
                        .aria_label(SharedString::from(provenance(model)))
                        .px(px(space(1)))
                        .text_size(px(11.0))
                        .text_color(theme.ink_muted)
                        .truncate()
                        .child(provenance(model)),
                )
                .into_any_element(),
        )
    }

    pub(super) fn white_balance_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let position = self.editor.as_ref()?.picker.menu?;
        let items = CHOICES
            .into_iter()
            .map(|preset| {
                let chosen: overlays::Chosen = Box::new(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.picker.menu = None;
                        editor.apply_white_balance_preset(preset);
                    }
                    cx.notify();
                }));
                (preset.name(), chosen)
            })
            .collect();
        Some(
            overlays::menu(
                "editor-wb-menu",
                "White balance",
                position,
                &self.theme,
                items,
                cx.listener(|this, _, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.picker.menu = None;
                    }
                    cx.notify();
                }),
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn a_click_on_a_cropped_photo_lands_on_the_whole_photo_under_it() {
        let whole = AdjustmentModel::default();
        let near = |found: Option<(f32, f32)>, wanted: (f32, f32)| {
            found.is_some_and(|(x, y)| (x - wanted.0).abs() < 0.01 && (y - wanted.1).abs() < 0.01)
        };
        assert!(near(uncropped((600, 400), &whole, (0.3, 0.7)), (0.3, 0.7)));
        let right_half = AdjustmentModel {
            crop: raw_core::types::Crop {
                left: 0.5,
                ..raw_core::types::Crop::IDENTITY
            },
            ..whole.clone()
        };
        assert!(near(
            uncropped((600, 400), &right_half, (0.5, 0.5)),
            (0.75, 0.5)
        ));
        assert!(near(
            uncropped((600, 400), &right_half, (0.0, 1.0)),
            (0.5, 1.0)
        ));
        let straightened = AdjustmentModel {
            crop: raw_core::types::Crop {
                angle: 20.0,
                ..raw_core::types::Crop::IDENTITY
            },
            ..whole
        };
        assert!(near(
            uncropped((600, 400), &straightened, (0.5, 0.5)),
            (0.5, 0.5)
        ));
        assert_eq!(uncropped((600, 400), &straightened, (0.0, 0.0)), None);
    }

    #[test]
    fn a_named_illuminant_is_authored_and_as_shot_gives_the_camera_back() {
        let rest = AdjustmentModel::default();
        assert_eq!(chosen(&rest), WhiteBalancePreset::AsShot);
        let cloudy = with_preset(&rest, WhiteBalancePreset::Cloudy).unwrap();
        assert_eq!((cloudy.temperature, cloudy.tint), (6500.0, 10.0));
        assert!(cloudy.temperature_seen && cloudy.tint_seen);
        assert_eq!(chosen(&cloudy), WhiteBalancePreset::Cloudy);
        assert_eq!(provenance(&cloudy), "White balance: Cloudy");
        let back = with_preset(&cloudy, WhiteBalancePreset::AsShot).unwrap();
        assert_eq!(back, rest);
        assert!(with_preset(&rest, WhiteBalancePreset::Auto).is_none());
        assert!(with_preset(&rest, WhiteBalancePreset::Custom).is_none());
    }

    #[test]
    fn a_moved_slider_reads_custom() {
        let cloudy = with_preset(&AdjustmentModel::default(), WhiteBalancePreset::Cloudy).unwrap();
        let moved = AdjustmentModel {
            temperature: 6600.0,
            wb_source: WbSource::Manual,
            ..cloudy
        };
        assert_eq!(chosen(&moved), WhiteBalancePreset::Custom);
        assert_eq!(provenance(&moved), "White balance: Manual");
    }

    #[test]
    fn a_sample_records_where_it_was_taken() {
        let sample = WbSample {
            temperature: 4800.0,
            tint: -6.0,
            algorithm_version: 3,
        };
        let model = with_sample(&AdjustmentModel::default(), (0.25, 0.5), sample);
        assert_eq!((model.temperature, model.tint), (4800.0, -6.0));
        assert_eq!(model.wb_source, WbSource::Sampled);
        assert_eq!(
            provenance(&model),
            "White balance: Sampled · (0.250, 0.500) · version 3"
        );
        assert_eq!(chosen(&model), WhiteBalancePreset::Custom);
    }

    #[test]
    fn a_click_is_read_against_the_drawn_photo() {
        let frame = Bounds::new(point(px(100.0), px(50.0)), size(px(400.0), px(200.0)));
        assert_eq!(
            within(frame, point(px(200.0), px(150.0))),
            Some((0.25, 0.5))
        );
        assert_eq!(within(frame, point(px(99.0), px(150.0))), None);
        assert_eq!(within(frame, point(px(200.0), px(251.0))), None);
    }
}
