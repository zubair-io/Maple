//! The copy-back backend: the production resident preview (`maple-gpu-preview`)
//! presents each tick into a BGRA8 texture sized for the viewport, which is copied
//! into double-buffered staging and handed to GPUI as an image. Each phase keeps its
//! own resident session, so a drag never reopens the refine session or vice versa.
use std::{sync::Arc, time::Instant};

use maple_gpu_preview::GpuPreview;
use raw_gpu::{CancelToken, GpuContext};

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
        let started = Instant::now();
        let viewport_edge = self.source.viewport_edge(&request.model, request.viewport);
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
        if !live
            .preview
            .render(ctx, raw, &source.bytes, &source.ext, &request.model, cancel)?
        {
            return Ok(false);
        }
        // A crop reopens the session with a new size; its readback follows.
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
            .edge(self.source.viewport_edge(&request.model, request.viewport));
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
        Ok([fast, refine]
            .into_iter()
            .fold(self.displaced.take(), newest)
            .map(|finished| finished.frame))
    }
}

fn newest(a: Option<Finished>, b: Option<Finished>) -> Option<Finished> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if a.sequence > b.sequence { a } else { b }),
        (a, b) => a.or(b),
    }
}
