//! The maple-surfaces photo grid drawn into a host `CAMetalLayer` (#6600).
//!
//! The host owns scrolling, reading files and decoding tiles; it passes the
//! scroll offset in and hands back `cell` × `cell` RGBA8 tiles for the ids
//! the grid asks for. Every entry runs on the host's main thread. The grid
//! shares the process GPU device with the editor but keeps its own surface.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use maple_surfaces::atlas::{AtlasShape, Slot};
use maple_surfaces::grid::{slots_needed, GridModel, TileInstance};
use maple_surfaces::layout::Spacing;
use maple_surfaces::render::GridRenderer;
use maple_surfaces::theme::GridColours;

use crate::error::{catch_panic, catch_panic_rc, set_last_error};
use crate::gpu_live::{shared_device, SharedDevice};

/// 320 px cells cover a 180 pt tile at 2x with little upscaling.
const CELL: u32 = 320;
const MIN_LAYERS: u32 = 3;
const MAX_ATLAS_SIDE: u32 = 4096;

/// Longest wait for a drawable that still counts as one being free: a quarter
/// of a 120 Hz refresh.
const FREE_DRAWABLE_WAIT: Duration = Duration::from_millis(2);

/// Lets the display catch up when every drawable is taken. Without it, one
/// late frame fills the queue and each frame after it waits a whole refresh on
/// the main thread; leaving one refresh out frees a drawable for the rest.
#[derive(Default)]
struct DrawableBacklog {
    is_full: bool,
}

impl DrawableBacklog {
    fn waited(&mut self, wait: Duration) {
        self.is_full = wait > FREE_DRAWABLE_WAIT;
    }

    /// Whether to leave this refresh out; never two in a row.
    fn takes_a_break(&mut self) -> bool {
        std::mem::take(&mut self.is_full)
    }
}

pub struct MapleGrid {
    surface: wgpu::Surface<'static>,
    device: std::sync::Arc<wgpu::Device>,
    queue: std::sync::Arc<wgpu::Queue>,
    config: wgpu::SurfaceConfiguration,
    renderer: GridRenderer,
    model: GridModel,
    tiles: Vec<TileInstance>,
    /// The last frame could not be drawn; draw again even if nothing changed.
    redraw: bool,
    backlog: DrawableBacklog,
}

fn atlas_shape(adapter: &wgpu::Adapter, screen_width: f32, screen_height: f32) -> AtlasShape {
    let limits = adapter.limits();
    let cells_per_side = (limits.max_texture_dimension_2d.min(MAX_ATLAS_SIDE) / CELL).max(1);
    let layers = slots_needed(screen_width, screen_height)
        .div_ceil(cells_per_side * cells_per_side)
        .max(MIN_LAYERS)
        .min(limits.max_texture_array_layers);
    AtlasShape {
        cell: CELL,
        cells_per_side,
        layers,
    }
}

/// # Safety
/// `layer` must be a valid `CAMetalLayer*` that outlives the grid.
unsafe fn create(
    layer: *mut c_void,
    screen_width: f32,
    screen_height: f32,
) -> Result<MapleGrid, String> {
    let SharedDevice {
        instance,
        adapter,
        device,
        queue,
    } = shared_device()?;
    let surface = instance
        .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))
        .map_err(|error| format!("grid surface: {error}"))?;
    let capabilities = surface.get_capabilities(adapter);
    let format = capabilities
        .formats
        .iter()
        .copied()
        .find(|format| !format.is_srgb())
        .or_else(|| capabilities.formats.first().copied())
        .ok_or("grid surface offers no format")?;
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: 1,
        height: 1,
        present_mode: wgpu::PresentMode::Fifo,
        // Three drawables. With two, one on screen and one queued, asking for
        // the next blocks the main thread until the display lets one go,
        // which on a 120 Hz phone missed almost every refresh while scrolling.
        desired_maximum_frame_latency: 2,
        alpha_mode: wgpu::CompositeAlphaMode::Opaque,
        view_formats: vec![],
    };
    surface.configure(device, &config);
    let shape = atlas_shape(adapter, screen_width, screen_height);
    let renderer = GridRenderer::new(device, format, shape);
    Ok(MapleGrid {
        surface,
        device: device.clone(),
        queue: queue.clone(),
        config,
        renderer,
        model: GridModel::new(shape),
        tiles: Vec::new(),
        redraw: false,
        backlog: DrawableBacklog::default(),
    })
}

impl MapleGrid {
    fn resize(&mut self, width: f32, height: f32, scale: f32) {
        self.model.set_viewport(width, height, scale);
        let max_side = self.device.limits().max_texture_dimension_2d;
        let (device_width, device_height) = self.model.device_size();
        let size = (device_width.min(max_side), device_height.min(max_side));
        if size != (self.config.width, self.config.height) {
            (self.config.width, self.config.height) = size;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn render(&mut self) -> Result<bool, String> {
        let dirty = self.model.take_dirty();
        if !dirty && !self.redraw {
            return Ok(false);
        }
        if self.backlog.takes_a_break() {
            self.redraw = true;
            return Ok(false);
        }
        let drawn = self.draw();
        self.redraw = drawn.is_err();
        drawn.map(|()| true)
    }

    fn draw(&mut self) -> Result<(), String> {
        let asked = Instant::now();
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                self.surface
                    .get_current_texture()
                    .map_err(|error| format!("grid frame: {error}"))?
            }
            Err(error) => return Err(format!("grid frame: {error}")),
        };
        self.backlog.waited(asked.elapsed());
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.model.fill_instances(&mut self.tiles);
        self.renderer.draw(
            &self.device,
            &self.queue,
            &view,
            (self.config.width, self.config.height),
            self.model.scale(),
            &self.tiles,
        );
        frame.present();
        Ok(())
    }
}

/// Opens a grid drawing into `layer`. `screen_width` × `screen_height`
/// (points) is the largest window it will fill; the tile atlas is sized to
/// show all of it plus prefetch. Returns null on failure (see
/// `maple_last_error`). Call `maple_grid_resize` before the first render.
///
/// # Safety
/// `layer` must be a valid `CAMetalLayer*` that outlives the grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_create(
    layer: *mut c_void,
    screen_width: f32,
    screen_height: f32,
) -> *mut MapleGrid {
    if layer.is_null() {
        set_last_error("grid_create: layer null".into());
        return std::ptr::null_mut();
    }
    catch_panic("grid_create", std::ptr::null_mut(), || {
        match create(layer, screen_width, screen_height) {
            Ok(grid) => Box::into_raw(Box::new(grid)),
            Err(message) => {
                set_last_error(format!("grid_create: {message}"));
                std::ptr::null_mut()
            }
        }
    })
}

/// # Safety
/// `grid` is null or came from `maple_grid_create` and is not used again.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_destroy(grid: *mut MapleGrid) {
    if !grid.is_null() {
        catch_panic("grid_destroy", (), || drop(Box::from_raw(grid)));
    }
}

/// Runs `body` on a live grid; null grids and panics return `fallback`.
unsafe fn with_grid<T>(
    entry: &str,
    grid: *mut MapleGrid,
    fallback: T,
    body: impl FnOnce(&mut MapleGrid) -> T,
) -> T {
    match grid.as_mut() {
        Some(grid) => catch_panic(entry, fallback, || body(grid)),
        None => fallback,
    }
}

/// The viewport in points and the backing scale factor.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_resize(
    grid: *mut MapleGrid,
    width: f32,
    height: f32,
    scale: f32,
) {
    with_grid("grid_resize", grid, (), |grid| {
        grid.resize(width, height, scale)
    });
}

/// Starts over with `folders` folder tiles followed by `photos` photos;
/// tiles still being decoded are dropped when they arrive.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_items(grid: *mut MapleGrid, folders: u32, photos: u32) {
    with_grid("grid_set_items", grid, (), |grid| {
        grid.model.set_items(folders, photos)
    });
}

/// Lists `folders` folder tiles and `photos` photos anew where the reader is.
/// `previous` holds `folders + photos` entries: the index each item had
/// before, or a negative number for a new one. Items that stay keep their
/// tiles and loads.
///
/// # Safety
/// `grid` is null or a live grid; `previous` points at `folders + photos`
/// readable entries.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_keep_items(
    grid: *mut MapleGrid,
    folders: u32,
    photos: u32,
    previous: *const i32,
) {
    with_grid("grid_keep_items", grid, (), |grid| {
        let count = folders.saturating_add(photos) as usize;
        let previous = if previous.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(previous, count)
        };
        grid.model.keep_items(folders, photos, previous);
    });
}

/// How photo tiles sit: `columns` fixed across (0 for adaptive columns at
/// least 180 pt wide), with `gap`, `padding` and corner `radius` in points.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_spacing(
    grid: *mut MapleGrid,
    columns: u32,
    gap: f32,
    padding: f32,
    radius: f32,
) {
    with_grid("grid_set_spacing", grid, (), |grid| {
        grid.model.set_spacing(Spacing {
            columns: (columns > 0).then_some(columns),
            gap: gap.max(0.0),
            padding: padding.max(0.0),
            radius: radius.max(0.0),
        })
    });
}

/// Draws in the light theme's colours, or in the dark theme's, as a new grid does.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_light(grid: *mut MapleGrid, light: bool) {
    with_grid("grid_set_light", grid, (), |grid| {
        grid.renderer.set_colours(if light {
            GridColours::light()
        } else {
            GridColours::dark()
        });
        grid.redraw = true;
    });
}

/// Room in points kept below the last row for a bar floating over the grid.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_bottom_inset(grid: *mut MapleGrid, inset: f32) {
    with_grid("grid_set_bottom_inset", grid, (), |grid| {
        grid.model.set_bottom_inset(inset)
    });
}

/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_scroll(grid: *mut MapleGrid, scroll: f32) {
    with_grid("grid_set_scroll", grid, (), |grid| {
        grid.model.set_scroll(scroll)
    });
}

/// How far, in points, the host's scroller is pulled past the top (negative)
/// or bottom (positive) edge during an elastic bounce; the tiles follow it.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_set_overscroll(grid: *mut MapleGrid, overscroll: f32) {
    with_grid("grid_set_overscroll", grid, (), |grid| {
        grid.model.set_overscroll(overscroll)
    });
}

/// The scroll offset in points, after clamping or a selection move.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_scroll(grid: *mut MapleGrid) -> f32 {
    with_grid("grid_scroll", grid, 0.0, |grid| grid.model.scroll())
}

/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_content_height(grid: *mut MapleGrid) -> f32 {
    with_grid("grid_content_height", grid, 0.0, |grid| {
        grid.model.content_height()
    })
}

/// The first item of the topmost row on screen, or -1 when the grid is empty.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_first_shown(grid: *mut MapleGrid) -> i32 {
    with_grid("grid_first_shown", grid, -1, |grid| {
        grid.model.shown_items().next().map_or(-1, |id| id as i32)
    })
}

/// The side, in pixels, of the square RGBA8 tiles `maple_grid_deliver` takes.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_cell(grid: *mut MapleGrid) -> u32 {
    with_grid("grid_cell", grid, 0, |grid| grid.model.shape().cell)
}

/// The next item to decode, best first, or -1 when nothing is wanted now.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_next_request(grid: *mut MapleGrid) -> i32 {
    with_grid("grid_next_request", grid, -1, |grid| {
        grid.model.next_request().map_or(-1, |id| id as i32)
    })
}

/// A decoded tile for `id`: `cell` × `cell` RGBA8, `len` bytes. Returns 1
/// when it was kept, 0 when no longer needed, -1 for a wrong size, 99 for a
/// contained panic.
///
/// # Safety
/// `grid` is null or a live grid; `rgba` points at `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_deliver(
    grid: *mut MapleGrid,
    id: u32,
    rgba: *const u8,
    len: usize,
) -> i32 {
    deliver(grid, id, rgba, len, GridModel::deliver)
}

/// A quick stand-in for `id`, drawn until `maple_grid_deliver` replaces it;
/// the load for `id` goes on. Takes and returns what `maple_grid_deliver`
/// does.
///
/// # Safety
/// `grid` is null or a live grid; `rgba` points at `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_deliver_preview(
    grid: *mut MapleGrid,
    id: u32,
    rgba: *const u8,
    len: usize,
) -> i32 {
    deliver(grid, id, rgba, len, GridModel::deliver_preview)
}

unsafe fn deliver(
    grid: *mut MapleGrid,
    id: u32,
    rgba: *const u8,
    len: usize,
    place: fn(&mut GridModel, u32) -> Option<Slot>,
) -> i32 {
    let Some(grid) = grid.as_mut() else {
        return 0;
    };
    catch_panic_rc("grid_deliver", || {
        if rgba.is_null() || len != grid.model.shape().cell_bytes() {
            grid.model.fail(id);
            set_last_error(format!("grid_deliver: tile of {len} bytes"));
            return -1;
        }
        let pixels = std::slice::from_raw_parts(rgba, len);
        match place(&mut grid.model, id) {
            Some(slot) => i32::from(grid.renderer.upload(&grid.queue, slot, pixels)),
            None => 0,
        }
    })
}

/// The load for `id` waits for a download or a retry and leaves its place to
/// the next tile.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_wait(grid: *mut MapleGrid, id: u32) {
    with_grid("grid_wait", grid, (), |grid| grid.model.wait(id));
}

/// The next item whose load the reader scrolled away from, or -1. The host
/// stops it; ask until -1 before `maple_grid_next_request`.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_next_dropped(grid: *mut MapleGrid) -> i32 {
    with_grid("grid_next_dropped", grid, -1, |grid| {
        grid.model.next_dropped().map_or(-1, |id| id as i32)
    })
}

/// Decoding `id` failed; it shows as failed.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_fail(grid: *mut MapleGrid, id: u32) {
    with_grid("grid_fail", grid, (), |grid| grid.model.fail(id));
}

/// Selects the tile under a viewport point (points); returns it or -1.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_click(grid: *mut MapleGrid, x: f32, y: f32) -> i32 {
    with_grid("grid_click", grid, -1, |grid| {
        grid.model.click(x, y).map_or(-1, |id| id as i32)
    })
}

/// Moves the selection and scrolls it into view; returns it or -1.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_move_selection(
    grid: *mut MapleGrid,
    columns: i32,
    rows: i32,
) -> i32 {
    with_grid("grid_move_selection", grid, -1, |grid| {
        grid.model
            .move_selection(columns, rows)
            .map_or(-1, |id| id as i32)
    })
}

/// Selects tile `index` and scrolls it into view. Returns the index, -1 when
/// it is out of range, 99 for a contained panic.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_select(grid: *mut MapleGrid, index: u32) -> i32 {
    with_grid("grid_select", grid, -1, |grid| {
        grid.model.select(index).map_or(-1, |id| id as i32)
    })
}

/// Draws if anything changed. Returns 1 when it drew, 0 when nothing
/// changed, -1 when the surface failed (see `maple_last_error`), 99 for a
/// contained panic.
///
/// # Safety
/// `grid` is null or a live grid.
#[no_mangle]
pub unsafe extern "C" fn maple_grid_render(grid: *mut MapleGrid) -> i32 {
    let Some(grid) = grid.as_mut() else {
        return 0;
    };
    catch_panic_rc("grid_render", || match grid.render() {
        Ok(drew) => i32::from(drew),
        Err(message) => {
            set_last_error(format!("grid_render: {message}"));
            -1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_queue_leaves_one_refresh_out() {
        let mut backlog = DrawableBacklog::default();
        assert!(!backlog.takes_a_break());
        backlog.waited(Duration::from_millis(8));
        assert!(backlog.takes_a_break());
        assert!(!backlog.takes_a_break());
    }

    #[test]
    fn a_free_drawable_leaves_none_out() {
        let mut backlog = DrawableBacklog::default();
        backlog.waited(Duration::from_micros(300));
        assert!(!backlog.takes_a_break());
        backlog.waited(Duration::from_millis(8));
        backlog.waited(Duration::from_micros(300));
        assert!(!backlog.takes_a_break());
    }
}
