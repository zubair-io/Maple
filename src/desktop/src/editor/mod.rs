//! The editor (#6517): a photo developed live on the GPU canvas with the Light, Color,
//! Effects and Detail sliders beside it, as the Mac app's editor. Every change is saved
//! to the photo's XMP sidecar; the original is never touched.
mod auto;
pub mod canvas;
mod chrome;
pub mod copy_back;
pub mod cpu;
pub mod crop;
mod crop_toolbar;
mod crop_view;
mod framing;
mod header;
pub mod histogram;
pub mod history;
mod hsl;
mod panel;
pub mod readback;
pub mod render;
mod room;
mod save;
mod view;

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
    canvas::{EditorCanvas, Phase, Request, Source},
    copy_back::CopyBack,
    cpu::CpuCanvas,
    histogram::Histogram,
    history::History,
    render::Renderer,
    save::{Saved, Saver},
};
use crate::library::Photo;

const HISTOGRAM_INTERVAL: Duration = Duration::from_millis(350);

/// How long leaving the editor or quitting waits for its last save.
pub const SAVE_LIMIT: Duration = Duration::from_secs(3);

/// The groups the Mac editor's tool dock switches the panel between.
pub const GROUPS: [Group; 4] = [Group::Light, Group::Color, Group::Effects, Group::Detail];

/// The Color group holds the HSL mixer, so its edits count there.
pub fn in_group(control: Control, group: Group) -> bool {
    control.group() == group || (group == Group::Color && control.group() == Group::Hsl)
}

pub fn group_name(group: Group) -> &'static str {
    match group {
        Group::Light => "Light",
        Group::Color => "Color",
        Group::Effects => "Effects",
        Group::Detail => "Detail",
        Group::Film => "Film",
        Group::Hsl => "HSL",
    }
}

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
}

pub enum State {
    Opening,
    Ready(Box<Session>),
    Failed(SharedString),
}

/// The frame on screen and the crop it pictures.
pub struct Shown {
    pub image: Arc<RenderImage>,
    pub crop: Crop,
}

pub struct Editor {
    pub index: usize,
    pub photo: Photo,
    pub group: Group,
    /// The HSL band whose sliders the Color group shows, as an index into `HSL_BANDS`.
    pub hsl_band: usize,
    /// The crop tool, while it is open.
    pub crop: Option<crop::CropTool>,
    pub state: State,
    pub shown: Option<Shown>,
    /// The slider a drag is moving, if any.
    pub dragging: Option<Control>,
    pub error: Option<SharedString>,
    /// Leaving failed because the last save didn't reach the sidecar; the editor stays
    /// open to retry, or to leave without saving.
    pub close_failed: bool,
    pub histogram: Option<Histogram>,
    histogram_at: Option<Instant>,
    /// Auto is analysing the photo; it ignores further presses until it finishes.
    pub auto_running: bool,
    /// Where background work (frames, saves, Auto) reports back to the window.
    pub(crate) events: Option<futures::channel::mpsc::UnboundedSender<Event>>,
    generation: u64,
    saved_generation: u64,
    shown_generation: u64,
    viewport: (u32, u32),
    pub(crate) task: Option<Task<()>>,
}

impl Editor {
    pub fn new(index: usize, photo: Photo) -> Self {
        Self {
            index,
            photo,
            group: Group::Light,
            hsl_band: 0,
            crop: None,
            state: State::Opening,
            shown: None,
            dragging: None,
            error: None,
            close_failed: false,
            histogram: None,
            histogram_at: None,
            auto_running: false,
            events: None,
            generation: 0,
            saved_generation: 0,
            shown_generation: 0,
            viewport: (0, 0),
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
        self.state = State::Ready(Box::new(Session {
            history: History::new(&document),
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
    fn render_model(session: &Session, cropping: bool) -> AdjustmentModel {
        let mut model = session.document.model.clone();
        model.crop = framing::presented_crop(&model.crop, cropping);
        if needs_resolution(&model) {
            match session.imported_pair {
                Some(pair) => apply_pair(&mut model, pair),
                None => model.unresolved_auto_wb = false,
            }
        }
        model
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
        let cropping = self.cropping();
        let Some(session) = self.session_mut().filter(|_| viewport.0 > 0) else {
            return;
        };
        session.renderer.post(Request {
            model: Self::render_model(session, cropping),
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
        self.drop_crop_gesture();
        self.generation += 1;
        self.request();
        self.save();
        true
    }

    /// How many of a group's sliders are away from their default.
    pub fn edited_in(&self, group: Group) -> usize {
        self.session().map_or(0, |session| {
            Control::ALL
                .iter()
                .filter(|control| in_group(**control, group))
                .filter(|control| {
                    control.get(&session.document.model) != control.spec().default_f32
                })
                .count()
        })
    }

    /// Shows a frame; returns the image it replaces, for the window to free.
    pub fn adopt_frame(&mut self, frame: canvas::Frame) -> Option<Arc<RenderImage>> {
        if frame.generation < self.shown_generation {
            return Some(frame.image);
        }
        // A drag delivers frames faster than the curve can be read; the Mac waits
        // 350 ms between histogram refreshes for the same reason.
        let due = self
            .histogram_at
            .is_none_or(|at| at.elapsed() >= HISTOGRAM_INTERVAL);
        if frame.phase == Phase::Refine || due {
            self.histogram = Histogram::of_image(&frame.image).or(self.histogram.take());
            self.histogram_at = Some(Instant::now());
        }
        self.shown_generation = frame.generation;
        let replaced = self.shown.replace(Shown {
            image: frame.image,
            crop: frame.crop,
        });
        replaced.map(|shown| shown.image)
    }
}

/// Rounds a slider value to the control's step and keeps it in range.
pub fn snap(control: Control, value: f32) -> f32 {
    let (min, max) = control.spec().range;
    let step = control.step();
    ((value / step).round() * step).clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_values_snap_to_their_step_inside_their_range() {
        assert_eq!(snap(Control::Exposure, 1.234), 1.23);
        assert_eq!(snap(Control::Contrast, 12.6), 13.0);
        let (_, max) = Control::Exposure.spec().range;
        assert_eq!(snap(Control::Exposure, max + 3.0), max);
    }
}
