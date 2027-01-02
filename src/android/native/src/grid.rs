#![cfg(target_os = "android")]

//! Browse's photo grid drawn by `maple-surfaces` into a SurfaceView (#6599,
//! behind the Rust grid setting). The host calls everything from the main
//! thread; sizes are in dp with the display density as the scale.

use maple_surfaces::atlas::AtlasShape;
use maple_surfaces::grid::{slots_needed, GridModel, TileInstance};
use maple_surfaces::layout::Spacing;
use maple_surfaces::render::GridRenderer;
use raw_core::canvas::rubber_band;
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
};
use std::{ffi::c_void, ptr::NonNull, rc::Rc};

#[path = "grid_abi.rs"]
mod abi;
#[path = "grid_zoom.rs"]
mod zoom;

const CELL: u32 = 320;
const MAX_ATLAS_SIDE: u32 = 4096;

pub struct AndroidGrid {
    ctx: Rc<raw_gpu::GpuContext>,
    surface: Option<wgpu::Surface<'static>>,
    config: wgpu::SurfaceConfiguration,
    redraw: bool,
    renderer: GridRenderer,
    model: GridModel,
    tiles: Vec<TileInstance>,
}

impl AndroidGrid {
    /// The host keeps `window` acquired until this grid is dropped.
    pub unsafe fn new(
        ctx: Rc<raw_gpu::GpuContext>,
        window: NonNull<c_void>,
        screen_width: f32,
        screen_height: f32,
    ) -> Result<Self, String> {
        let surface = create_surface(&ctx, window)?;
        let capabilities = surface.get_capabilities(&ctx.adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| {
                matches!(
                    format,
                    wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
                )
            })
            .or_else(|| capabilities.formats.first().copied())
            .ok_or("Android surface has no compatible format")?;
        let limits = ctx.device.limits();
        let cells_per_side = (limits.max_texture_dimension_2d.min(MAX_ATLAS_SIDE) / CELL).max(1);
        let layers = slots_needed(screen_width, screen_height)
            .div_ceil(cells_per_side * cells_per_side)
            .clamp(1, limits.max_texture_array_layers.max(1));
        let shape = AtlasShape {
            cell: CELL,
            cells_per_side,
            layers,
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: 1,
            height: 1,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: capabilities
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
        };
        let renderer = GridRenderer::new(&ctx.device, format, shape);
        Ok(Self {
            ctx,
            surface: Some(surface),
            config,
            redraw: false,
            renderer,
            model: GridModel::new(shape),
            tiles: Vec::new(),
        })
    }

    /// The SurfaceView went away; the grid keeps its tiles for the next one.
    pub fn detach(&mut self) {
        self.surface = None;
        self.model.cancel_requests();
    }

    /// Draws into a new window straight away with the tiles it kept, so a
    /// return to Browse never shows an empty surface.
    pub unsafe fn attach(&mut self, window: NonNull<c_void>) -> Result<(), String> {
        let surface = create_surface(&self.ctx, window)?;
        if !surface
            .get_capabilities(&self.ctx.adapter)
            .formats
            .contains(&self.config.format)
        {
            return Err("Android surface changed format".to_owned());
        }
        if self.config.width > 1 {
            surface.configure(&self.ctx.device, &self.config);
        }
        self.surface = Some(surface);
        self.redraw = true;
        Ok(())
    }

    pub fn cell(&self) -> u32 {
        self.model.shape().cell
    }

    pub fn resize(&mut self, width: f32, height: f32, density: f32) {
        self.model.set_viewport(width, height, density);
        let (device_width, device_height) = self.model.device_size();
        if (device_width, device_height) != (self.config.width, self.config.height) {
            self.config.width = device_width;
            self.config.height = device_height;
            if let Some(surface) = &self.surface {
                surface.configure(&self.ctx.device, &self.config);
            }
            self.redraw = true;
        }
    }

    pub fn set_items(&mut self, folders: u32, photos: u32) {
        self.model.set_items(folders, photos);
    }

    pub fn set_bottom_inset(&mut self, inset: f32) {
        self.model.set_bottom_inset(inset);
    }

    pub fn set_spacing(&mut self, spacing: Spacing) {
        self.model.set_spacing(spacing);
    }

    pub fn content_height(&self) -> f32 {
        self.model.content_height()
    }

    pub fn set_scroll(&mut self, scroll: f32) {
        self.model.set_scroll(scroll);
    }

    pub fn scroll(&self) -> f32 {
        self.model.scroll()
    }

    /// How far a finger has pulled past the top (negative) or the bottom
    /// (positive) edge; the tiles follow it with growing resistance.
    pub fn set_pull(&mut self, pull: f32) {
        let height = f64::from(self.model.device_size().1) / f64::from(self.model.scale());
        self.model
            .set_overscroll(rubber_band(f64::from(pull), height) as f32);
    }

    pub fn next_request(&mut self) -> Option<u32> {
        self.model.next_request()
    }

    /// A picture that is not final stands in while its load goes on, and
    /// leaves its loading place to the next tile.
    pub fn deliver(&mut self, id: u32, rgba: &[u8], is_final: bool) -> bool {
        let slot = if is_final {
            self.model.deliver(id)
        } else {
            self.model.wait(id);
            self.model.deliver_preview(id)
        };
        match slot {
            Some(slot) => self.renderer.upload(&self.ctx.queue, slot, rgba),
            None => false,
        }
    }

    pub fn reload(&mut self, id: u32) {
        self.model.reload(id);
    }

    pub fn fail(&mut self, id: u32) {
        self.model.fail(id);
    }

    pub fn click(&mut self, x: f32, y: f32) -> Option<u32> {
        self.model.click(x, y)
    }

    /// Draws if anything changed; returns whether it drew.
    pub fn render(&mut self) -> Result<bool, String> {
        let dirty = self.model.take_dirty();
        let Some(surface) = &self.surface else {
            return Ok(false);
        };
        if self.config.width <= 1 || !(dirty || self.redraw) {
            return Ok(false);
        }
        let frame = match surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => {
                surface.configure(&self.ctx.device, &self.config);
                surface
                    .get_current_texture()
                    .map_err(|error| error.to_string())?
            }
            Err(error) => return Err(error.to_string()),
        };
        self.redraw = false;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.model.fill_instances(&mut self.tiles);
        self.renderer.draw(
            &self.ctx.device,
            &self.ctx.queue,
            &view,
            (self.config.width, self.config.height),
            self.model.scale(),
            &self.tiles,
        );
        frame.present();
        Ok(true)
    }
}

unsafe fn create_surface(
    ctx: &raw_gpu::GpuContext,
    window: NonNull<c_void>,
) -> Result<wgpu::Surface<'static>, String> {
    ctx.instance
        .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: RawDisplayHandle::Android(AndroidDisplayHandle::new()),
            raw_window_handle: RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(window)),
        })
        .map_err(|error| error.to_string())
}
