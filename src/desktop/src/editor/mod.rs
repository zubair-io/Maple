//! The editor (#6517): a photo developed live on the GPU canvas with the Light, Color,
//! Effects and Detail sliders beside it, as the Mac app's editor. Every change is saved
//! to the photo's XMP sidecar; the original is never touched.
mod auto;
pub mod canvas;
mod chrome;
mod compare;
pub mod copy_back;
pub mod cpu;
pub mod crop;
mod crop_toolbar;
mod crop_view;
mod curve;
mod curve_edit;
mod curve_plot;
mod curve_splits;
mod curve_view;
mod demosaic;
mod detail;
mod film;
mod framing;
mod grade;
mod groups;
mod header;
pub(crate) mod heal;
pub mod histogram;
pub mod history;
mod hsl;
mod lens;
mod lens_import;
mod lens_profile;
mod line_slider;
pub(crate) mod masks;
mod more;
mod panel;
pub(crate) mod pointer;
mod profile;
pub mod readback;
pub mod render;
mod room;
mod save;
mod scopes;
mod slider_keys;
#[cfg(target_os = "macos")]
pub mod surface;
mod view;
mod wb_pad;
mod white_balance;
mod zoom;

pub use groups::{group_name, in_group, snap, GROUPS};
pub use save::Closing;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{RenderImage, SharedString, Task};
use maple_sidecar::{
    controls::{Control, Group},
    white_balance::WhiteBalance,
    SidecarDocument, SidecarStore,
};
use raw_core::{
    stages::imported_auto_wb::{apply_pair, needs_resolution},
    types::{adjustment::AdjustmentModel, Crop},
};

use self::{
    canvas::{EditorCanvas, Phase, Pixels, Request, Source},
    copy_back::CopyBack,
    cpu::CpuCanvas,
    histogram::Histogram,
    history::History,
    render::Renderer,
    save::{Saved, Saver},
};
use crate::{lens_store, library::Photo};

const HISTOGRAM_INTERVAL: Duration = Duration::from_millis(350);

/// How long leaving the editor or quitting waits for its last save.
pub const SAVE_LIMIT: Duration = Duration::from_secs(3);

/// What the background open reads before the first frame can be requested.
pub struct Opened {
    source: Arc<Source>,
    store: SidecarStore,
    document: SidecarDocument,
    white_balance: Option<WhiteBalance>,
}

impl Opened {
    pub fn read(photo: &Photo) -> Result<Self, String> {
        let sidecar = photo
            .sidecar_target()
            .ok_or("This photo has no place for a sidecar")?;
        let (store, document) =
            SidecarStore::open_sidecar(sidecar).map_err(|error| error.to_string())?;
        let source = Arc::new(Source::open(photo)?);
        let white_balance = source
            .raw
            .as_ref()
            .and_then(|raw| WhiteBalance::from_raw(raw).ok());
        Ok(Self {
            source,
            store,
            document,
            white_balance,
        })
    }
}

/// Where the editor's background work reports back to the window.
pub enum Event {
    Frame(render::Delivered),
    Saved(Box<Saved>),
    WhiteBalanceEstimated((f32, f32)),
    Auto(Box<auto::Outcome>),
    WhiteBalanceSampled(Box<white_balance::Sampled>),
    RangeSampled(Box<masks::sample::Sampled>),
}

pub struct Session {
    source: Arc<Source>,
    pub document: SidecarDocument,
    saver: Saver,
    renderer: Renderer,
    white_balance: Option<WhiteBalance>,
    /// A name-only imported Auto white balance, once estimated (#4669).
    imported_pair: Option<(f32, f32)>,
    history: History,
    /// The settings the photo opened with, for before and after.
    opened: AdjustmentModel,
    lenses: lens_profile::Lenses,
}

pub enum State {
    Opening,
    Ready(Box<Session>),
    Failed(SharedString),
}

/// The frame on screen and the crop it pictures.
pub struct Shown {
    pub pixels: Pixels,
    pub phase: Phase,
    /// Its size in pixels.
    pub size: (u32, u32),
    pub crop: Crop,
}

pub struct Editor {
    pub index: usize,
    pub photo: Photo,
    pub group: Group,
    /// The HSL band whose sliders the Color group shows, as an index into `HSL_BANDS`.
    pub hsl_band: usize,
    /// The film category tab chosen in the Film group; until one is, the applied look's.
    pub film_category: Option<raw_core::film_catalog::FilmCategory>,
    /// Colour grading's wheel or edge being dragged, and where the panel drew its parts.
    pub grade: grade::Gestures,
    /// The tone curve's shown family and channel, and the point or split a drag holds.
    pub curve: curve::CurveState,
    /// The crop tool, while it is open.
    pub crop: Option<crop::CropTool>,
    pub state: State,
    pub shown: Option<Shown>,
    /// The slider a drag is moving, if any.
    pub dragging: Option<Control>,
    /// The slider the arrow keys move.
    pub keyed: Option<Control>,
    /// The panel is put away, leaving the tool rail.
    pub(crate) folded: bool,
    pub error: Option<SharedString>,
    /// Leaving failed because the last save didn't reach the sidecar; the editor stays
    /// open to retry, or to leave without saving.
    pub close_failed: bool,
    pub histogram: Option<Histogram>,
    histogram_at: Option<Instant>,
    pub(crate) scopes_open: bool,
    pub(crate) scopes: Option<scopes::Scopes>,
    /// Auto is analysing the photo; it ignores further presses until it finishes.
    pub auto_running: bool,
    pub auto_fit: Option<raw_core::view::auto_profile::AutoFitOutcome>,
    /// Where background work (frames, saves, Auto) reports back to the window.
    pub(crate) events: Option<futures::channel::mpsc::UnboundedSender<Event>>,
    generation: u64,
    saved_generation: u64,
    shown_generation: u64,
    /// Frames asked for before this show a picture since withdrawn.
    wanted_from: Option<Instant>,
    viewport: (u32, u32),
    pub(crate) zoom: zoom::EditorZoom,
    detail: detail::Detail,
    comparison: compare::Comparison,
    pub(crate) picker: white_balance::Picker,
    pub(crate) masks: masks::Masks,
    pub(crate) heal: heal::Heal,
    pub(crate) task: Option<Task<()>>,
}

impl Editor {
    pub fn new(index: usize, photo: Photo) -> Self {
        Self {
            index,
            photo,
            group: Group::Light,
            hsl_band: 0,
            film_category: None,
            grade: grade::Gestures::default(),
            curve: curve::CurveState::default(),
            crop: None,
            state: State::Opening,
            shown: None,
            dragging: None,
            keyed: None,
            folded: false,
            error: None,
            close_failed: false,
            histogram: None,
            histogram_at: None,
            scopes_open: false,
            scopes: None,
            auto_running: false,
            auto_fit: None,
            events: None,
            generation: 0,
            saved_generation: 0,
            shown_generation: 0,
            wanted_from: None,
            viewport: (0, 0),
            zoom: zoom::EditorZoom::default(),
            detail: detail::Detail::default(),
            comparison: compare::Comparison::default(),
            picker: white_balance::Picker::default(),
            masks: masks::Masks::default(),
            heal: heal::Heal::default(),
            task: None,
        }
    }

    pub fn session(&self) -> Option<&Session> {
        match &self.state {
            State::Ready(session) => Some(session),
            _ => None,
        }
    }

    fn session_mut(&mut self) -> Option<&mut Session> {
        match &mut self.state {
            State::Ready(session) => Some(session),
            _ => None,
        }
    }

    /// Starts rendering and saving once the photo and its sidecar are read.
    pub fn opened(
        &mut self,
        opened: Opened,
        send: impl Fn(Event) -> bool + Clone + Send + 'static,
    ) {
        let Opened {
            source,
            store,
            document,
            white_balance,
        } = opened;
        let frames = {
            let send = send.clone();
            move |frame| send(Event::Frame(frame))
        };
        let canvas_source = source.clone();
        let renderer = Renderer::start(
            move || {
                Ok(match CopyBack::open(canvas_source.clone()) {
                    Ok(gpu) => {
                        crate::diag::log(format!("editor: copy-back on {}", gpu.adapter()));
                        Box::new(gpu) as Box<dyn EditorCanvas>
                    }
                    Err(reason) => {
                        crate::diag::log(format!("editor: CPU develop ({reason})"));
                        Box::new(CpuCanvas::new(canvas_source))
                    }
                })
            },
            frames,
        );
        let saved = send.clone();
        let saver = Saver::start(store, move |done| {
            saved(Event::Saved(Box::new(done)));
        });
        if let (true, Some(raw)) = (needs_resolution(&document.model), source.raw.clone()) {
            std::thread::spawn(move || {
                let cancel = std::sync::atomic::AtomicBool::new(false);
                let estimate = raw_core::stages::imported_auto_wb::estimate(
                    &raw,
                    raw_core::CancelToken::new(&cancel),
                );
                if let Ok(pair) = estimate {
                    send(Event::WhiteBalanceEstimated(pair));
                }
            });
        }
        lens_store::restore(
            lens_store::folder().as_deref(),
            &document.model.lens_profile,
        );
        self.state = State::Ready(Box::new(Session {
            history: History::new(&document),
            opened: document.model.clone(),
            lenses: lens_profile::Lenses::of(source.raw.as_deref()),
            source,
            document,
            saver,
            renderer,
            white_balance,
            imported_pair: None,
        }));
        self.request();
    }

    /// Sizes the next frames to the canvas; a new size renders again.
    pub fn set_viewport(&mut self, viewport: (u32, u32)) {
        if viewport != self.viewport && viewport.0 > 0 && viewport.1 > 0 {
            self.viewport = viewport;
            self.request();
        }
    }

    /// What the canvas renders: an unresolved imported Auto shows As Shot until its
    /// estimate arrives, then the estimate, without writing either to the sidecar. The
    /// crop tool shows the whole photo, straightened, under its overlay.
    fn render_model(session: &Session, cropping: bool, original: bool) -> AdjustmentModel {
        let mut model = session.pictured(original);
        model.crop = framing::presented_crop(&model.crop, cropping);
        if needs_resolution(&model) {
            match session.imported_pair {
                Some(pair) => apply_pair(&mut model, pair),
                None => model.unresolved_auto_wb = false,
            }
        }
        model
    }

    /// Asks for a picture that replaces the one asked for before, rather than continuing
    /// it: a frame still developing for the old one is not shown.
    fn request_instead(&mut self) {
        self.wanted_from = Some(Instant::now());
        self.request();
    }

    fn request(&mut self) {
        let viewport = self.viewport;
        let generation = self.generation;
        // Until a frame is up, render sharp: opening shows the photo once, at full
        // quality, rather than a soft frame and then a sharp one.
        let phase = if self.shown.is_some() {
            Phase::Fast
        } else {
            Phase::Refine
        };
        let (cropping, original) = (self.cropping(), self.showing_original());
        let Some(session) = self.session().filter(|_| viewport.0 > 0) else {
            return;
        };
        let model = Self::render_model(session, cropping, original);
        let model = self.masks.brushes.bound(model, session.source.display);
        let Some(session) = self.session_mut() else {
            return;
        };
        session.renderer.post(Request {
            model,
            viewport,
            phase,
            generation,
            issued: Instant::now(),
        });
    }

    /// The value a slider shows: white balance in the camera's own scale.
    pub fn value(&self, control: Control) -> Option<f32> {
        let session = self.session()?;
        let model = &session.document.model;
        Some(match (control, &session.white_balance) {
            (Control::Temperature | Control::Tint, Some(white_balance)) => {
                let (temperature, tint) = session
                    .imported_pair
                    .filter(|_| needs_resolution(model))
                    .unwrap_or_else(|| white_balance.values(model));
                if control == Control::Temperature {
                    temperature
                } else {
                    tint
                }
            }
            _ => control.get(model),
        })
    }

    /// Whether the photo has the slider: rasters carry no camera white balance.
    pub fn enabled(&self, control: Control) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let white_balance = matches!(control, Control::Temperature | Control::Tint);
        let raster = session.source.raw.is_none();
        (!white_balance || session.white_balance.is_some())
            && !(raster && matches!(control, Control::Contrast | Control::Whites))
            && (control.group() != Group::Lens || lens::scales(session, control))
    }

    /// Moves a slider; the canvas follows at once and the sidecar when the drag ends.
    pub fn set(&mut self, control: Control, value: f32) {
        let value = snap(control, value);
        let Some(session) = self.session_mut() else {
            return;
        };
        let mut model = session.document.model.clone();
        let result = match (&session.white_balance, control) {
            (Some(white_balance), Control::Temperature | Control::Tint) => {
                if let Some(pair) = session.imported_pair.filter(|_| needs_resolution(&model)) {
                    apply_pair(&mut model, pair);
                }
                white_balance.edit(&mut model, control, value)
            }
            _ => control.set(&mut model, value),
        };
        match result {
            Ok(()) if model != session.document.model => {
                session.document.model = model;
                self.generation += 1;
                self.request();
            }
            Ok(()) => {}
            Err(error) => self.error = Some(error.into()),
        }
    }

    pub fn reset(&mut self, control: Control) {
        self.set(control, control.spec().default_f32);
        self.save();
    }

    /// Clears every develop setting, keeping crop, culling and foreign XMP.
    pub fn reset_all(&mut self) {
        let Some(session) = self.session_mut() else {
            return;
        };
        if let Err(error) = session.document.reset_develop() {
            self.error = Some(error.to_string().into());
            return;
        }
        self.generation += 1;
        self.request();
        self.save();
    }

    pub fn adopt_estimate(&mut self, pair: (f32, f32)) {
        if let Some(session) = self.session_mut() {
            session.imported_pair = Some(pair);
            self.request();
        }
    }

    /// Steps back through the edit history; false when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        let next = self
            .session_mut()
            .and_then(|session| session.history.undo(&session.document));
        self.restore(next)
    }

    pub fn redo(&mut self) -> bool {
        let next = self
            .session_mut()
            .and_then(|session| session.history.redo(&session.document));
        self.restore(next)
    }

    pub fn can_undo(&self) -> bool {
        self.session()
            .is_some_and(|session| session.history.can_undo(&session.document))
    }

    pub fn can_redo(&self) -> bool {
        self.session()
            .is_some_and(|session| session.history.can_redo(&session.document))
    }

    /// Puts back a step's develop settings and XML; culling stays as it is now.
    fn restore(&mut self, document: Option<SidecarDocument>) -> bool {
        let Some((document, session)) = document.zip(self.session_mut()) else {
            return false;
        };
        session.document = document;
        self.dragging = None;
        self.grade.held = None;
        self.masks.held = None;
        self.masks.grabbed = None;
        self.masks.brushes.drop_stroke();
        self.heal.grabbed = None;
        self.curve.release();
        self.drop_crop_gesture();
        self.generation += 1;
        self.request_instead();
        self.save();
        true
    }

    /// How many of a group's sliders are edited, with the tone curve's drawn curves.
    pub fn edited_in(&self, group: Group) -> usize {
        self.session().map_or(0, |session| {
            let model = &session.document.model;
            let sliders = Control::ALL
                .iter()
                .filter(|control| in_group(**control, group))
                .filter(|control| control.get(model) != control.spec().default_f32)
                .count();
            let curves = (group == Group::Curve).then(|| curve::edited_curves(model));
            let look = usize::from(group == Group::Film && !model.film_look.is_empty());
            sliders + curves.unwrap_or(0) + look
        })
    }

    /// Shows a frame; returns the image it replaces, for the window to free.
    pub fn adopt_frame(&mut self, frame: canvas::Frame) -> Option<Arc<RenderImage>> {
        let withdrawn = self.wanted_from.is_some_and(|from| frame.issued < from);
        if withdrawn || frame.generation < self.shown_generation {
            return frame.pixels.into_image();
        }
        // A drag delivers frames faster than the curve can be read; the Mac waits
        // 350 ms between histogram refreshes for the same reason.
        let due = self
            .histogram_at
            .is_none_or(|at| at.elapsed() >= HISTOGRAM_INTERVAL);
        // A frame the window draws straight from the GPU has no pixels here; the
        // drag tick read back each histogram interval, and the refine frame, do.
        if let Some(image) = frame
            .pixels
            .image()
            .filter(|_| frame.phase == Phase::Refine || due)
        {
            self.histogram = Histogram::of_image(image).or(self.histogram.take());
            if self.scopes_open {
                self.scopes = scopes::Scopes::of_image(image).or(self.scopes.take());
            }
            self.histogram_at = Some(Instant::now());
        }
        self.shown_generation = frame.generation;
        self.auto_fit = frame.auto_fit.or(self.auto_fit);
        let replaced = self.shown.replace(Shown {
            pixels: frame.pixels,
            phase: frame.phase,
            size: frame.size,
            crop: frame.crop,
        });
        replaced.and_then(|shown| shown.pixels.into_image())
    }
}
