//! The GPU backend: the production resident preview (`maple-gpu-preview`) presents
//! each tick into a BGRA8 texture sized for the viewport, which is copied into
//! double-buffered staging and handed to GPUI as an image. Each phase keeps its own
//! resident session, so a drag never reopens the refine session or vice versa.
//!
//! On macOS a drag tick skips the copy: it presents into a surface the window draws
//! as it is (#6533). One drag tick per histogram interval, and the refine frame,
//! are still read back, for the histogram.
use std::{sync::Arc, time::Instant};

use maple_gpu_preview::GpuPreview;
use raw_gpu::{CancelToken, GpuContext};

#[cfg(target_os = "macos")]
use super::canvas::{FrameTimes, Pixels};
use super::{
    canvas::{EditorCanvas, Frame, Phase, Request, Source},
    cpu::CpuCanvas,
    readback::{Finished, Readback},
};

/// A viewport whose fitted edge moves less than this keeps its session: resizing
/// the window does not re-decode the photo for every few pixels.
const REOPEN_RATIO: f32 = 0.1;

struct Live {
    preview: GpuPreview,
    readback: Readback,
    edge: u32,
}

pub struct CopyBack {
    /// Keeps the photo's sensor decode until the drag session is warm, so the four
    /// develops of an open (each session's capture and its Auto fit) decode once.
    /// First, so it is released before the photo it names.
    sensor: Option<raw_core::pipeline::SensorShare>,
    // Declared before `ctx` so it drops first: its textures wrap the device's resources.
    /// Unopened until the first drag tick, and again after one fails to open; `Err` only
    /// for [`CopyBack::read_back_only`].
    #[cfg(target_os = "macos")]
    surfaces: Option<Result<super::surface::SharedTarget, String>>,
    /// When a drag tick was last read back: the histogram's pixels during a drag.
    #[cfg(target_os = "macos")]
    read_back_at: Option<Instant>,
    ctx: GpuContext,
    source: Arc<Source>,
    fast: Option<Live>,
    refine: Option<Live>,
    cpu: CpuCanvas,
    sequence: u64,
    /// Frames finished early, when a submit needed their staging buffer.
    displaced: Option<Finished>,
    adapter: String,
}

impl CopyBack {
    /// `Err` when there is no GPU or the photo is not a RAW: the editor then draws on the CPU.
    pub fn open(source: Arc<Source>) -> Result<Self, String> {
        if source.raw.is_none() {
            return Err("Only RAW photos develop on the GPU".into());
        }
        let ctx = GpuContext::new_blocking()?;
        let info = ctx.adapter.get_info();
        let sensor = source
            .raw
            .as_ref()
            .map(|raw| raw_core::pipeline::SensorShare::begin(raw));
        Ok(Self {
            #[cfg(target_os = "macos")]
            surfaces: None,
            #[cfg(target_os = "macos")]
            read_back_at: None,
            adapter: format!("{} ({:?})", info.name, info.backend),
            ctx,
            cpu: CpuCanvas::new(source.clone()),
            source,
            fast: None,
            refine: None,
            sequence: 0,
            displaced: None,
            sensor,
        })
    }

    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    /// Reads every frame back, drag ticks too: the benchmark's baseline.
    pub fn read_back_only(self) -> Self {
        #[cfg(target_os = "macos")]
        return Self {
            surfaces: Some(Err("reading every frame back".into())),
            ..self
        };
        #[cfg(not(target_os = "macos"))]
        self
    }

    /// Whether drag ticks may reach the window without a copy: on macOS, unless
    /// [`Self::read_back_only`].
    pub fn draws_surfaces(&self) -> bool {
        #[cfg(target_os = "macos")]
        return !matches!(self.surfaces, Some(Err(_)));
        #[cfg(not(target_os = "macos"))]
        false
    }
}

/// Presents a drag tick into a surface the window draws; `None` when none could be
/// opened, so the tick is read back and the next one tries again.
#[cfg(target_os = "macos")]
fn present_surface(
    ctx: &GpuContext,
    surfaces: &mut Option<Result<super::surface::SharedTarget, String>>,
    preview: &GpuPreview,
    developed: maple_gpu_preview::Developed,
) -> Result<Option<super::surface::Surface>, String> {
    let dims = preview.target().dims();
    let stale = matches!(surfaces, Some(Ok(target)) if target.dims() != dims);
    if surfaces.is_none() || stale {
        *surfaces = match super::surface::SharedTarget::new(ctx, dims) {
            Ok(target) => Some(Ok(target)),
            Err(reason) => {
                crate::diag::log(format!("editor: a drag tick is read back: {reason}"));
                None
            }
        };
    }
    match surfaces {
        Some(Ok(target)) => target
            .present(ctx, |texture| preview.present_into(ctx, developed, texture))
            .map(Some),
        _ => Ok(None),
    }
}

/// Whether the session in `slot` can render `phase` at `edge` without reopening. The
/// fast phase tolerates a nearby size; the sharp frame is drawn pixel for pixel, so
/// it reopens at the exact size once a resize settles.
fn fits(slot: &Option<Live>, edge: u32, phase: Phase) -> bool {
    slot.as_ref().is_some_and(|live| match phase {
        Phase::Fast => (live.edge as f32 - edge as f32).abs() <= live.edge as f32 * REOPEN_RATIO,
        Phase::Refine => live.edge == edge,
    })
}

/// The long edge to develop at for `request`. The session binds the whole uncropped
/// develop as one RGBA f32 buffer, so it is held to what the device binds.
fn held_edge(ctx: &GpuContext, source: &Source, request: &Request) -> u32 {
    let bytes = u64::from(ctx.device.limits().max_storage_buffer_binding_size);
    source.held_edge(
        source.viewport_edge(&request.model, request.viewport),
        bytes / 16,
    )
}

/// The phase's session at `edge`, opened (or reopened) as needed. `None` when cancelled.
fn live<'a>(
    ctx: &GpuContext,
    source: &Source,
    slot: &'a mut Option<Live>,
    request: &Request,
    edge: u32,
    cancel: &CancelToken,
) -> Result<Option<&'a mut Live>, String> {
    if !fits(slot, edge, request.phase) {
        let raw = source.raw.as_ref().expect("checked at open");
        let Some(preview) = GpuPreview::open_cancellable_presenting(
            ctx,
            raw,
            &source.bytes,
            &source.ext,
            &request.model,
            edge,
            wgpu::TextureFormat::Bgra8Unorm,
            cancel,
        )?
        else {
            return Ok(None);
        };
        let readback = Readback::new(ctx, preview.target().dims());
        *slot = Some(Live {
            preview,
            readback,
            edge,
        });
    }
    Ok(slot.as_mut())
}

impl EditorCanvas for CopyBack {
    fn submit(&mut self, request: &Request, cancel: &CancelToken) -> Result<bool, String> {
        self.sequence += 1;
        let sequence = self.sequence;
        if GpuPreview::validate(&request.model).is_err() {
            let submitted = self.cpu.submit(request, cancel)?;
            let developed = self
                .cpu
                .finished(false)?
                .map(|frame| Finished { sequence, frame });
            self.displaced = newest(self.displaced.take(), developed);
            return Ok(submitted);
        }
        self.cpu.release();
        let started = Instant::now();
        let viewport_edge = held_edge(&self.ctx, &self.source, request);
        let mut edge = request.phase.edge(viewport_edge);
        let (ctx, source) = (&self.ctx, &self.source);
        // Until the fast session is warm, a drag tick renders on the refine session:
        // a sharper tick now beats waiting for a second decode.
        let borrow_refine = request.phase == Phase::Fast
            && !fits(&self.fast, edge, Phase::Fast)
            && fits(&self.refine, Phase::Refine.edge(viewport_edge), Phase::Fast);
        let slot = match request.phase {
            Phase::Fast if borrow_refine => &mut self.refine,
            Phase::Fast => &mut self.fast,
            Phase::Refine => &mut self.refine,
        };
        if borrow_refine {
            edge = Phase::Refine.edge(viewport_edge);
        }
        let Some(live) = live(ctx, source, slot, request, edge, cancel)? else {
            return Ok(false);
        };
        let raw = source.raw.as_ref().expect("checked at open");
        let Some(developed) =
            live.preview
                .develop(ctx, raw, &source.bytes, &source.ext, &request.model, cancel)?
        else {
            return Ok(false);
        };
        // Surfaces have no pixels here, so one drag tick per histogram refresh is read
        // back, as the Mac app refreshes it while dragging. Until that read-back is
        // collected, ticks keep reading back: a newer surface frame would supersede it.
        #[cfg(target_os = "macos")]
        let histogram_due = self
            .read_back_at
            .is_none_or(|at| at.elapsed() >= READ_BACK_INTERVAL);
        #[cfg(target_os = "macos")]
        let read_back_pending = live.readback.busy()
            || self
                .displaced
                .as_ref()
                .is_some_and(|displaced| displaced.frame.pixels.image().is_some());
        #[cfg(target_os = "macos")]
        if request.phase == Phase::Fast && !histogram_due && !read_back_pending {
            let developed_at = Instant::now();
            if let Some(surface) =
                present_surface(ctx, &mut self.surfaces, &live.preview, developed)?
            {
                let frame = Frame {
                    pixels: Pixels::Surface(surface),
                    size: live.preview.target().dims(),
                    phase: request.phase,
                    crop: request.model.crop,
                    generation: request.generation,
                    issued: request.issued,
                    times: FrameTimes {
                        submit_ms: ms(developed_at - started),
                        ready_ms: ms(developed_at.elapsed()),
                        unpad_ms: 0.0,
                    },
                    auto_fit: live.preview.auto_fit(),
                };
                self.displaced = newest(self.displaced.take(), Some(Finished { sequence, frame }));
                return Ok(true);
            }
        }
        #[cfg(target_os = "macos")]
        {
            self.read_back_at = Some(Instant::now());
        }
        live.preview
            .present_into(ctx, developed, live.preview.target())?;
        // A new crop shape resizes the presented frame; its readback follows.
        if live.readback.size() != live.preview.target().dims() {
            live.readback = Readback::new(ctx, live.preview.target().dims());
        }
        let displaced = live.readback.submit(
            ctx,
            live.preview.target().texture(),
            request.clone(),
            sequence,
            started,
        )?;
        self.displaced = newest(self.displaced.take(), displaced);
        Ok(true)
    }

    fn warm(&mut self, request: &Request, cancel: &CancelToken) -> Result<(), String> {
        if GpuPreview::validate(&request.model).is_err() {
            self.sensor = None;
            return Ok(());
        }
        let edge = request
            .phase
            .edge(held_edge(&self.ctx, &self.source, request));
        let slot = match request.phase {
            Phase::Fast => &mut self.fast,
            Phase::Refine => &mut self.refine,
        };
        let warmed = live(&self.ctx, &self.source, slot, request, edge, cancel)?.is_some();
        if warmed && self.refine.is_some() && self.fast.is_some() {
            self.sensor = None;
        }
        Ok(())
    }

    fn finished(&mut self, wait: bool) -> Result<Option<Frame>, String> {
        let busy = self
            .fast
            .iter()
            .chain(&self.refine)
            .any(|live| live.readback.busy());
        let wait = wait && busy;
        let fast = match self.fast.as_mut() {
            Some(live) => live.readback.finished(&self.ctx, wait)?,
            None => None,
        };
        let refine = match self.refine.as_mut() {
            Some(live) => live.readback.finished(&self.ctx, wait)?,
            None => None,
        };
        let finished = [fast, refine]
            .into_iter()
            .fold(self.displaced.take(), newest);
        Ok(finished.map(|finished| {
            let session = match finished.frame.phase {
                Phase::Fast => &self.fast,
                Phase::Refine => &self.refine,
            };
            Frame {
                auto_fit: session.as_ref().and_then(|live| live.preview.auto_fit()),
                ..finished.frame
            }
        }))
    }
}

/// The window takes a drag frame's pixels once per `HISTOGRAM_INTERVAL` from when it
/// adopted the last; the slack keeps read-back latency from landing one just early.
#[cfg(target_os = "macos")]
const READ_BACK_INTERVAL: std::time::Duration =
    super::HISTOGRAM_INTERVAL.saturating_add(std::time::Duration::from_millis(100));

#[cfg(target_os = "macos")]
fn ms(duration: std::time::Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn newest(a: Option<Finished>, b: Option<Finished>) -> Option<Finished> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if a.sequence > b.sequence { a } else { b }),
        (a, b) => a.or(b),
    }
}
