#![cfg(target_os = "android")]

//! Browse's photo grid drawn by `maple-surfaces` into a SurfaceView. The host calls everything from the main
//! thread; sizes are in dp with the display density as the scale.

use maple_surfaces::atlas::AtlasShape;
use maple_surfaces::grid::{slots_needed, GridModel, TileInstance};
use maple_surfaces::layout::Spacing;
use maple_surfaces::marks::Mark;
use maple_surfaces::picture::draw_picture;
use maple_surfaces::places::Places;
use maple_surfaces::render::GridRenderer;
use maple_surfaces::zoom::Rect;
use raw_core::canvas::rubber_band;
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
};
use std::{ffi::c_void, ptr::NonNull, rc::Rc};

#[path = "grid_abi.rs"]
mod abi;
#[path = "grid_labels.rs"]
mod labels;
#[path = "grid_photos.rs"]
mod photos;
#[path = "grid_zoom.rs"]
mod zoom;

/// Every Android window takes it.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const MAX_ATLAS_SIDE: u32 = 2880;
/// Enough for a phone to pinch to eight columns.
const MIN_SLOTS: u32 = 160;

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
    /// A grid with nowhere to draw yet; see [`Self::attach`].
    pub fn new(ctx: Rc<raw_gpu::GpuContext>, screen_width: f32, screen_height: f32) -> Self {
        let limits = ctx.device.limits();
        let shape = AtlasShape::photos(
            slots_needed(screen_width, screen_height).max(MIN_SLOTS),
            limits.max_texture_dimension_2d.min(MAX_ATLAS_SIDE),
            limits.max_texture_array_layers,
        );
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: FORMAT,
            width: 1,
            height: 1,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
        };
        Self {
            surface: None,
            config,
            redraw: false,
            renderer: GridRenderer::new(&ctx.device, FORMAT, shape),
            model: GridModel::new(shape),
            tiles: Vec::new(),
            ctx,
        }
    }

    /// The SurfaceView went away; the grid keeps its tiles for the next one.
    pub fn detach(&mut self) {
        self.surface = None;
        self.model.cancel_requests();
    }

    /// Draws into a new window straight away with the tiles it kept, so a
    /// return to Browse never shows an empty surface. The host keeps `window`
    /// acquired until the next attach or detach.
    pub unsafe fn attach(&mut self, window: NonNull<c_void>) -> Result<(), String> {
        let surface = create_surface(&self.ctx, window)?;
        if !surface
            .get_capabilities(&self.ctx.adapter)
            .formats
            .contains(&self.config.format)
        {
            return Err("Android surface has no RGBA format".to_owned());
        }
        if self.config.width > 1 {
            surface.configure(&self.ctx.device, &self.config);
        }
        self.surface = Some(surface);
        self.redraw = true;
        Ok(())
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

    /// Where the photos go; see [`GridModel::arrange`]. `previous` is `None`
    /// when they are the same photos.
    pub fn arrange(&mut self, rects: &[f32], height: f32, previous: Option<&[i32]>) -> bool {
        let rects = rects
            .chunks_exact(4)
            .map(|rect| Rect {
                x: rect[0],
                y: rect[1],
                width: rect[2],
                height: rect[3],
            })
            .collect();
        let Some(places) = Places::new(rects, height) else {
            return false;
        };
        match previous {
            Some(previous) => self.model.arrange(places, previous),
            None => self.model.set_places(places),
        }
        true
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
        let max_layers = self.ctx.device.limits().max_texture_array_layers;
        if let Some(shape) = self.model.grow(max_layers) {
            self.renderer.grow(&self.ctx.device, &self.ctx.queue, shape);
        }
        self.model.next_request()
    }

    /// A picture that isn't sharp stands in while its load goes on, and
    /// leaves its loading place to the next tile.
    pub fn deliver(&mut self, id: u32, size: (u32, u32), rgba: &[u8], is_sharp: bool) -> bool {
        if !is_sharp {
            self.model.wait(id);
        }
        match self.model.deliver_photo(id, size.0, size.1, is_sharp) {
            Some(tile) => self.renderer.upload_photo(&self.ctx.queue, tile, rgba),
            None => false,
        }
    }

    pub fn set_mark(&mut self, number: u32, mark: Mark, rgba: &[u8]) -> bool {
        let (device, queue) = (&self.ctx.device, &self.ctx.queue);
        self.model.set_mark(number, mark)
            && self.renderer.upload_mark(device, queue, number, mark, rgba)
    }

    /// Width and height in device pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Draws into `pixels`, RGBA8 of [`Self::size`], instead of a window.
    pub fn draw_into(&mut self, pixels: &mut [u8]) -> Result<(), String> {
        self.model.fill_instances(&mut self.tiles);
        draw_picture(
            &mut self.renderer,
            (&self.ctx.device, &self.ctx.queue),
            (self.config.width, self.config.height),
            self.model.scale(),
            &self.tiles,
            pixels,
        )
    }

    /// Draws if anything changed; returns whether it drew. A window that isn't
    /// ready is tried again on the next call.
    pub fn render(&mut self) -> Result<bool, String> {
        let dirty = self.model.take_dirty();
        let Some(surface) = &self.surface else {
            return Ok(false);
        };
        if self.config.width <= 1 || !(dirty || self.redraw) {
            return Ok(false);
        }
        self.redraw = true;
        let frame = match surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => {
                surface.configure(&self.ctx.device, &self.config);
                return Ok(false);
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(false),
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
