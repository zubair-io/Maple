//! One RAW on `raw-gpu`'s resident live chain, read back to BGRA for GPUI each tick (option (a) of
//! #6489), or with `--zero-copy` handed to GPUI as a shared texture (Windows #6519, Linux #6520,
//! macOS #6518).
use std::{path::Path, time::Instant};

use raw_core::{
    gpu_host::{
        capture::{develop_capture_prefix_rgba_cancellable, LiveCreative},
        live_profile::LiveProfile,
    },
    pipeline::{self, RawInput, RenderQuality},
    stages::perspective::Homography,
    types::adjustment::AdjustmentModel,
    RawImage,
};
use raw_gpu::{CancelToken, GpuContext, LiveSession, PresentGeometry, PresentTexture};

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct TickTimes {
    pub chain_submit_ms: f64,
    pub gpu_done_ms: f64,
    pub readback_ms: f64,
    pub bgra_ms: f64,
}

pub enum Pixels {
    Bgra(Vec<u8>),
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    Shared(crate::shared::Frame),
}

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels,
    pub times: TickTimes,
}

pub struct Source {
    pub raw: RawImage,
    pub bytes: Vec<u8>,
    pub ext: String,
}

impl Source {
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("dng")
            .to_ascii_lowercase();
        let raw = raw_core::decode::decode_bytes(&bytes, &ext).map_err(|e| e.to_string())?;
        Ok(Self { raw, bytes, ext })
    }
}

pub struct Canvas {
    // Declared before `ctx` so it drops first: its textures wrap the device's raw resources.
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    shared: Option<crate::shared::SharedTarget>,
    ctx: GpuContext,
    session: LiveSession,
    target: PresentTexture,
    creative: LiveCreative,
    profile: LiveProfile,
    sampling_scale: f32,
    geometry: PresentGeometry,
    staging: wgpu::Buffer,
    padded_row: u32,
    pub adapter: String,
    pub open_ms: f64,
    /// Why `--zero-copy` fell back to the copy-back path, if it did.
    pub fallback: Option<String>,
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn geometry(raw: &RawImage) -> PresentGeometry {
    let display_to_sensor = Homography(raw.orientation.display_to_sensor_matrix());
    if display_to_sensor == Homography::IDENTITY {
        PresentGeometry::IDENTITY
    } else {
        PresentGeometry::from_inverse(display_to_sensor.0)
    }
}

impl Canvas {
    pub fn open(
        source: &Source,
        model: &AdjustmentModel,
        long_edge: u32,
        zero_copy: bool,
    ) -> Result<Self, String> {
        if zero_copy
            && !cfg!(any(
                target_os = "windows",
                target_os = "linux",
                target_os = "macos"
            ))
        {
            return Err("--zero-copy runs on Windows, Linux and macOS only".into());
        }
        let started = Instant::now();
        // Linux needs the chain's device opened with external memory before it can share.
        #[cfg(target_os = "linux")]
        let (ctx, open_failure) = if zero_copy {
            match crate::shared::open_context() {
                Ok(ctx) => (ctx, None),
                Err(reason) => (GpuContext::new_blocking()?, Some(reason)),
            }
        } else {
            (GpuContext::new_blocking()?, None)
        };
        #[cfg(not(target_os = "linux"))]
        let ctx = GpuContext::new_blocking()?;
        let info = ctx.adapter.get_info();
        let adapter = format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);
        let capture = develop_capture_prefix_rgba_cancellable(
            &source.raw,
            &source.bytes,
            &source.ext,
            model,
            long_edge,
            raw_core::CancelToken::new(CancelToken::new().flag()),
        )?;
        let session = LiveSession::new(&ctx, &capture.rgba, capture.width, capture.height)?;
        session.reserve_resume_cut(&ctx);
        let dims = if source.raw.orientation.swaps_wh() {
            (capture.height, capture.width)
        } else {
            (capture.width, capture.height)
        };
        let target = PresentTexture::new(&ctx, dims)?;
        let profile = LiveProfile::new(
            &source.raw,
            &source.bytes,
            &source.ext,
            model,
            long_edge,
            None,
            0,
            capture.whites_anchor_ev,
        );
        let padded_row = (dims.0 * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("editor-canvas-readback"),
            size: u64::from(padded_row) * u64::from(dims.1),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        let (shared, fallback) = if zero_copy {
            #[cfg(target_os = "linux")]
            let opened = match open_failure {
                Some(reason) => Err(reason),
                None => crate::shared::SharedTarget::new(&ctx, dims),
            };
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            let opened = crate::shared::SharedTarget::new(&ctx, dims);
            match opened {
                Ok(shared) => (Some(shared), None),
                Err(reason) => (None, Some(reason)),
            }
        } else {
            (None, None)
        };
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        let fallback = None;
        Ok(Self {
            geometry: geometry(&source.raw),
            ctx,
            session,
            target,
            creative: capture.creative,
            profile,
            sampling_scale: capture.nr_sampling_scale,
            staging,
            padded_row,
            #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
            shared,
            adapter,
            open_ms: ms(started),
            fallback,
        })
    }

    pub fn dims(&self) -> (u32, u32) {
        self.target.dims()
    }

    /// Exposure-only ticks stay inside the decoded prefix, so the session is never rebuilt.
    pub fn tick(&mut self, model: &AdjustmentModel) -> Result<Frame, String> {
        let submit = Instant::now();
        self.profile.update(model);
        self.creative.apply(model, &mut self.profile.inputs)?;
        self.profile.inputs.nr_sampling_scale = self.sampling_scale;
        self.profile.inputs.target_primaries = 0;
        let index = self
            .session
            .render_chain_to_f32(&self.ctx, &self.profile.inputs, &CancelToken::new())?
            .ok_or("tick cancelled")?;
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        if self.shared.is_some() {
            return self.present_shared(index, submit);
        }
        self.target
            .present(&self.ctx, &self.session, index, self.geometry)?;
        let chain_submit_ms = ms(submit);
        let done = Instant::now();
        let _ = self.ctx.device.poll(wgpu::Maintain::Wait);
        let gpu_done_ms = ms(done);
        let read = Instant::now();
        let rgba = self.read_back()?;
        let readback_ms = ms(read);
        let swizzle = Instant::now();
        let (width, height) = self.dims();
        let bgra = to_bgra(&rgba, width, height, self.padded_row);
        Ok(Frame {
            width,
            height,
            pixels: Pixels::Bgra(bgra),
            times: TickTimes {
                chain_submit_ms,
                gpu_done_ms,
                readback_ms,
                bgra_ms: ms(swizzle),
            },
        })
    }

    /// No readback: GPUI waits on the chain's fence on the GPU. A slot frees once the window has
    /// drawn a newer frame, which the spike's one-frame-in-flight pacing guarantees.
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    fn present_shared(&mut self, index: usize, submit: Instant) -> Result<Frame, String> {
        let shared = self.shared.as_mut().ok_or("no shared target")?;
        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        let frame = loop {
            if let Some(frame) = shared.present(&self.ctx, &self.session, index, self.geometry)? {
                break frame;
            }
            if Instant::now() > deadline {
                return Err("GPUI stopped drawing the shared canvas".into());
            }
            std::thread::sleep(std::time::Duration::from_micros(500));
        };
        let (width, height) = self.target.dims();
        Ok(Frame {
            width,
            height,
            pixels: Pixels::Shared(frame),
            times: TickTimes {
                chain_submit_ms: ms(submit),
                ..TickTimes::default()
            },
        })
    }

    pub fn zero_copy(&self) -> bool {
        #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
        return self.shared.is_some();
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        false
    }

    fn read_back(&self) -> Result<Vec<u8>, String> {
        let (width, height) = self.dims();
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("editor-canvas-copy"),
            });
        encoder.copy_texture_to_buffer(
            self.target.texture().as_image_copy(),
            wgpu::ImageCopyBuffer {
                buffer: &self.staging,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.ctx.queue.submit(Some(encoder.finish()));
        let slice = self.staging.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        let _ = self.ctx.device.poll(wgpu::Maintain::Wait);
        receiver
            .recv()
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        let bytes = slice.get_mapped_range().to_vec();
        self.staging.unmap();
        Ok(bytes)
    }
}

/// GPUI uploads BGRA; the readback rows carry wgpu's 256-byte padding.
pub fn to_bgra(rgba: &[u8], width: u32, height: u32, row: u32) -> Vec<u8> {
    let (width, row) = (width as usize * 4, row as usize);
    let mut bgra = vec![0; width * height as usize];
    for (target, source) in bgra.chunks_exact_mut(width).zip(rgba.chunks(row)) {
        target.copy_from_slice(&source[..width]);
        target
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|pixel| pixel.swap(0, 2));
    }
    bgra
}

/// The CPU fallback the shells use when the GPU fails: a full Preview-quality develop per tick.
pub fn cpu_tick(source: &Source, model: &AdjustmentModel, long_edge: u32) -> Result<Frame, String> {
    let started = Instant::now();
    let (width, height, rgb, _) = pipeline::render_from_raw_with_auto_fit(
        &source.raw,
        model,
        RenderQuality::Preview,
        Some(RawInput::Bytes {
            bytes: &source.bytes,
            ext: &source.ext,
        }),
        Some(long_edge),
        None,
    )
    .map_err(|error| error.to_string())?;
    let chain_submit_ms = ms(started);
    let swizzle = Instant::now();
    let mut bgra = vec![255; rgb.len() / 3 * 4];
    for (target, source) in bgra
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(rgb.as_chunks::<3>().0)
    {
        target[..3].copy_from_slice(&[source[2], source[1], source[0]]);
    }
    Ok(Frame {
        width,
        height,
        pixels: Pixels::Bgra(bgra),
        times: TickTimes {
            chain_submit_ms,
            bgra_ms: ms(swizzle),
            ..TickTimes::default()
        },
    })
}
