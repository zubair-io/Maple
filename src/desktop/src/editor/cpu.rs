//! The CPU develop the editor falls back to: rasters, a machine without a usable GPU,
//! and edits the GPU chain cannot draw yet (an imported curve past its capacity).
//! Each submit renders synchronously, so `finished` only hands the frame over.
use std::{sync::Arc, time::Instant};

use maple_gpu_preview::film;
use raw_core::{
    pipeline::{self, ExportDepth, ExportPixels, RawInput, SensorShare},
    view::encode::TargetPrimaries,
};

use super::canvas::{EditorCanvas, Frame, FrameTimes, Phase, Request, Source};

type Developed = (
    u32,
    u32,
    Vec<u8>,
    Option<raw_core::view::auto_profile::AutoFitOutcome>,
);

/// Up to this size a RAW's drag tick develops at the sharp frame's size. The camera
/// buffer and the Auto fit are kept per size, so a smaller tick would repeat both; on a
/// larger canvas the extra pixels of every tick cost more than that.
const SHARP_TICK_EDGE: u32 = 2048;

pub struct CpuCanvas {
    /// Held from the first develop, so a slider tick starts after the sensor and
    /// lens stages. First, so it is released before the photo it names.
    share: Option<SensorShare>,
    source: Arc<Source>,
    done: Option<Frame>,
}

impl CpuCanvas {
    pub fn new(source: Arc<Source>) -> Self {
        Self {
            share: None,
            source,
            done: None,
        }
    }

    /// Frees what ticks kept, once another canvas draws the photo.
    pub fn release(&mut self) {
        self.share = None;
    }

    fn develop(&mut self, request: &Request) -> Result<Developed, String> {
        let viewport_edge = self.source.viewport_edge(&request.model, request.viewport);
        let phase = match self.source.raw {
            Some(_) if viewport_edge <= SHARP_TICK_EDGE => Phase::Refine,
            _ => request.phase,
        };
        let edge = phase.edge(viewport_edge);
        let (model, film) = film::renderable(&request.model)?;
        let lut = film.as_ref().map(|film| film.lut);
        if let (None, Some(raw)) = (&self.share, &self.source.raw) {
            self.share = Some(SensorShare::for_edits(raw));
        }
        let source = &self.source;
        match &source.raw {
            Some(raw) => pipeline::render_from_raw_with_auto_fit(
                raw,
                &model,
                pipeline::RenderQuality::Preview,
                Some(RawInput::Bytes {
                    bytes: &source.bytes,
                    ext: &source.ext,
                }),
                Some(edge),
                lut,
            ),
            None => pipeline::render_export_raster(
                &source.bytes,
                &model,
                Some(edge),
                TargetPrimaries::Srgb,
                ExportDepth::Eight,
                lut,
            )
            .and_then(|(width, height, pixels)| match pixels {
                ExportPixels::Eight(rgb) => Ok((width, height, rgb, None)),
                ExportPixels::Sixteen(_) => Err(raw_core::error::Error::Pipeline(
                    "An eight-bit develop returned sixteen bits".into(),
                )),
            }),
        }
        .map_err(|error| error.to_string())
    }
}

impl EditorCanvas for CpuCanvas {
    fn submit(&mut self, request: &Request, cancel: &raw_gpu::CancelToken) -> Result<bool, String> {
        if cancel.is_cancelled() {
            return Ok(false);
        }
        let started = Instant::now();
        // Handed over even when superseded meanwhile, so a drag faster than the develop
        // still moves the photo.
        let (width, height, rgb, auto_fit) = self.develop(request)?;
        let submit_ms = started.elapsed().as_secs_f64() * 1000.0;
        let swizzle = Instant::now();
        let bgra = rgb
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[red, green, blue]| [blue, green, red, 255])
            .collect();
        let times = FrameTimes {
            submit_ms,
            ready_ms: 0.0,
            unpad_ms: swizzle.elapsed().as_secs_f64() * 1000.0,
        };
        self.done = Some(Frame {
            auto_fit,
            ..Frame::from_bgra(bgra, (width, height), request, times)?
        });
        Ok(true)
    }

    fn finished(&mut self, _wait: bool) -> Result<Option<Frame>, String> {
        Ok(self.done.take())
    }
}
