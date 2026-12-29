//! The maple-surfaces grid in a browser `<canvas>` (#6558 spike).
//!
//! The page owns everything around the grid: scrolling (a native scroller
//! whose offset it passes in), reading files and decoding tiles in workers.
//! This module owns layout, what to load next, the tile atlas and drawing.

#![cfg(target_arch = "wasm32")]

mod zoom;

use maple_surfaces::atlas::AtlasShape;
use maple_surfaces::grid::GridModel;
use maple_surfaces::grid::TileInstance;
use maple_surfaces::render::GridRenderer;
use wasm_bindgen::prelude::*;

/// 320 px cells cover a 180 pt tile at 2x with little upscaling.
const CELL: u32 = 320;
const MIN_LAYERS: u32 = 3;

#[wasm_bindgen]
pub struct WebGrid {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    renderer: GridRenderer,
    model: GridModel,
    tiles: Vec<TileInstance>,
    backend: String,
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
    let backend = format!("{:?}", info.backend);
    let max_side = adapter.limits().max_texture_dimension_2d;
    let cells_per_side = (max_side.min(4096) / CELL).max(1);
    let needed = maple_surfaces::grid::slots_needed(screen_width, screen_height);
    let layers = needed
        .div_ceil(cells_per_side * cells_per_side)
        .max(MIN_LAYERS)
        .min(adapter.limits().max_texture_array_layers);
    let shape = AtlasShape {
        cell: CELL,
        cells_per_side,
        layers,
    };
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
        alpha_mode: capabilities
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto),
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
        backend,
    })
}

/// Transit's dark theme as CSS custom properties for the page's chrome.
#[wasm_bindgen(js_name = transitCss)]
pub fn transit_css() -> String {
    maple_surfaces::theme::css_variables()
}

#[wasm_bindgen]
impl WebGrid {
    /// "BrowserWebGpu" or "Gl".
    #[wasm_bindgen(getter)]
    pub fn backend(&self) -> String {
        self.backend.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn cell(&self) -> u32 {
        self.model.shape().cell
    }

    #[wasm_bindgen(getter)]
    pub fn capacity(&self) -> u32 {
        self.model.shape().capacity()
    }

    #[wasm_bindgen(js_name = setItems)]
    pub fn set_items(&mut self, folders: u32, photos: u32) {
        self.model.set_items(folders, photos);
    }

    /// Height in device pixels of the folder picture inside a `cell` square.
    #[wasm_bindgen(js_name = folderRows)]
    pub fn folder_rows(&self) -> u32 {
        maple_surfaces::layout::folder_pixels(self.model.shape().cell).1
    }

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

    /// The next item to decode, or -1 when nothing is wanted.
    #[wasm_bindgen(js_name = nextRequest)]
    pub fn next_request(&mut self) -> i32 {
        self.model.next_request().map_or(-1, |id| id as i32)
    }

    /// A decoded `cell` × `cell` RGBA8 tile for `id`. Returns whether it was kept.
    pub fn deliver(&mut self, id: u32, rgba: &[u8]) -> bool {
        match self.model.deliver(id) {
            Some(slot) => self.renderer.upload(&self.queue, slot, rgba),
            None => false,
        }
    }

    pub fn fail(&mut self, id: u32) {
        self.model.fail(id);
    }

    /// Selects the tile under a viewport point; returns it or -1.
    pub fn click(&mut self, x: f32, y: f32) -> i32 {
        self.model.click(x, y).map_or(-1, |id| id as i32)
    }

    /// Moves the selection; returns the new selection or -1.
    #[wasm_bindgen(js_name = moveSelection)]
    pub fn move_selection(&mut self, columns: i32, rows: i32) -> i32 {
        self.model
            .move_selection(columns, rows)
            .map_or(-1, |id| id as i32)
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

    /// Counters for the page's stats line, as JSON.
    pub fn stats(&self) -> String {
        let stats = self.model.stats();
        let shown = self.model.shown_items();
        format!(
            "{{\"loaded\":{},\"inFlight\":{},\"failed\":{},\"delivered\":{},\"evicted\":{},\"skippedBeforeStart\":{},\"usedBytes\":{},\"shownFirst\":{},\"shownEnd\":{}}}",
            stats.loaded,
            stats.in_flight,
            stats.failed,
            stats.delivered,
            stats.evicted,
            stats.skipped_before_start,
            stats.used_bytes,
            shown.start,
            shown.end
        )
    }
}
