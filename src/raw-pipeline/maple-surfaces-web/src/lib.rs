//! The maple-surfaces grid in a browser `<canvas>`.
//!
//! The page owns everything around the photos: where they go, scrolling (a
//! native scroller whose offset it passes in), and reading and decoding them.
//! This module owns what to load next, the tile atlas, zooming and drawing.
//! Sizes are in CSS pixels.

#![cfg(target_arch = "wasm32")]

mod photos;
mod zoom;

use maple_surfaces::atlas::AtlasShape;
use maple_surfaces::grid::GridModel;
use maple_surfaces::grid::TileInstance;
use maple_surfaces::render::GridRenderer;
use wasm_bindgen::prelude::*;

const MAX_ATLAS_SIDE: u32 = 2880;
/// Enough for a phone to pinch to eight columns.
const MIN_SLOTS: u32 = 160;

#[wasm_bindgen]
pub struct WebGrid {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    renderer: GridRenderer,
    model: GridModel,
    tiles: Vec<TileInstance>,
}

/// Opens a GPU device on `canvas` (WebGPU, else WebGL2) and returns the grid.
/// The atlas holds every tile a `screen_width` × `screen_height` window
/// (CSS pixels) can show, plus prefetch.
#[wasm_bindgen(js_name = createGrid)]
pub async fn create_grid(
    canvas: web_sys::HtmlCanvasElement,
    screen_width: f32,
    screen_height: f32,
) -> Result<WebGrid, JsError> {
    console_error_panic_hook::set_once();
    let instance = wgpu::util::new_instance_with_webgpu_detection(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
        ..Default::default()
    })
    .await;
    let width = canvas.width().max(1);
    let height = canvas.height().max(1);
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|error| JsError::new(&format!("canvas surface: {error}")))?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
        .ok_or_else(|| JsError::new("no GPU adapter (WebGPU and WebGL2 both unavailable)"))?;
    let info = adapter.get_info();
    let shape = AtlasShape::photos(
        maple_surfaces::grid::slots_needed(screen_width, screen_height).max(MIN_SLOTS),
        adapter
            .limits()
            .max_texture_dimension_2d
            .min(MAX_ATLAS_SIDE),
        adapter.limits().max_texture_array_layers,
    );
    let limits = if info.backend == wgpu::Backend::Gl {
        wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
    } else {
        wgpu::Limits::default().using_resolution(adapter.limits())
    };
    let (device, queue) = adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("maple grid"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        )
        .await
        .map_err(|error| JsError::new(&format!("GPU device: {error}")))?;
    let capabilities = surface.get_capabilities(&adapter);
    let format = capabilities
        .formats
        .iter()
        .copied()
        .find(|format| !format.is_srgb())
        .or_else(|| capabilities.formats.first().copied())
        .ok_or_else(|| JsError::new("canvas offers no surface format"))?;
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width,
        height,
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 2,
        // The page shows through between the photos. A WebGL canvas does that
        // without being asked, and its surface lists only the opaque mode.
        alpha_mode: if info.backend == wgpu::Backend::Gl {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            wgpu::CompositeAlphaMode::PreMultiplied
        },
        view_formats: vec![],
    };
    surface.configure(&device, &config);
    let renderer = GridRenderer::new(&device, format, shape);
    Ok(WebGrid {
        surface,
        device,
        queue,
        config,
        renderer,
        model: GridModel::new(shape),
        tiles: Vec::new(),
    })
}

#[wasm_bindgen]
impl WebGrid {
    /// Viewport in CSS pixels and the device pixel ratio.
    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        self.model.set_viewport(width, height, scale);
        let (device_width, device_height) = self.model.device_size();
        if (device_width, device_height) != (self.config.width, self.config.height) {
            self.config.width = device_width;
            self.config.height = device_height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    #[wasm_bindgen(js_name = contentHeight)]
    pub fn content_height(&self) -> f32 {
        self.model.content_height()
    }

    #[wasm_bindgen(js_name = setScroll)]
    pub fn set_scroll(&mut self, scroll: f32) {
        self.model.set_scroll(scroll);
    }

    #[wasm_bindgen(getter)]
    pub fn scroll(&self) -> f32 {
        self.model.scroll()
    }

    /// Room above the photos for what the page scrolls with them.
    #[wasm_bindgen(js_name = setHead)]
    pub fn set_head(&mut self, head: f32) {
        self.model.set_head(head);
    }

    #[wasm_bindgen(js_name = setBottomInset)]
    pub fn set_bottom_inset(&mut self, inset: f32) {
        self.model.set_bottom_inset(inset);
    }

    /// Draws if anything changed; returns whether it drew.
    pub fn render(&mut self) -> Result<bool, JsError> {
        if !self.model.take_dirty() {
            return Ok(false);
        }
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                self.surface
                    .get_current_texture()
                    .map_err(|error| JsError::new(&format!("surface: {error}")))?
            }
            Err(error) => return Err(JsError::new(&format!("surface: {error}"))),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.model.fill_instances(&mut self.tiles);
        let size = (self.config.width, self.config.height);
        self.renderer.draw(
            &self.device,
            &self.queue,
            &view,
            size,
            self.model.scale(),
            &self.tiles,
        );
        frame.present();
        Ok(true)
    }
}
