//! What the grid would show, as pixels: a host lays them over a new surface
//! until the surface's own first frame is on screen.

use crate::grid::TileInstance;
use crate::render::GridRenderer;

const BYTES_PER_PIXEL: u32 = 4;

/// Draws `tiles` into `pixels`, `size` of RGBA8 without padding, and waits for
/// the GPU. `renderer` must have been made for [`wgpu::TextureFormat::Rgba8Unorm`].
///
/// # Errors
/// When `pixels` isn't the size's length or the GPU can't be read.
pub fn draw_picture(
    renderer: &mut GridRenderer,
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    size: (u32, u32),
    scale: f32,
    tiles: &[TileInstance],
    pixels: &mut [u8],
) -> Result<(), String> {
    let row = size.0 * BYTES_PER_PIXEL;
    if row == 0 || size.1 == 0 || pixels.len() != row as usize * size.1 as usize {
        return Err("Grid picture of the wrong size".to_owned());
    }
    let extent = wgpu::Extent3d {
        width: size.0,
        height: size.1,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("grid picture"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    renderer.draw(device, queue, &view, size, scale, tiles);

    let padded_row = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("grid picture"),
        size: u64::from(padded_row) * u64::from(size.1),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::ImageCopyBuffer {
            buffer: &buffer,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: None,
            },
        },
        extent,
    );
    queue.submit(Some(encoder.finish()));

    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device.poll(wgpu::Maintain::Wait);
    receiver
        .recv()
        .map_err(|_| "The grid picture never arrived".to_owned())?
        .map_err(|error| error.to_string())?;
    let mapped = buffer.slice(..).get_mapped_range();
    pixels
        .chunks_exact_mut(row as usize)
        .zip(mapped.chunks_exact(padded_row as usize))
        .for_each(|(out, drawn)| out.copy_from_slice(&drawn[..row as usize]));
    Ok(())
}
