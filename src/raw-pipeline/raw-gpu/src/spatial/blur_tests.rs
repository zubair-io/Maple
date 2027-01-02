//! The blur kernels slide a window along short runs: every border, run edge
//! and radius must still give raw-core's shrinking average.

use super::*;

/// The average of each pixel's in-bounds window, along x then y.
fn expected(plane: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let sweep = |src: &[f32], dim: usize, at: &dyn Fn(usize, usize) -> usize, lines: usize| {
        let mut out = vec![0.0f32; src.len()];
        for line in 0..lines {
            for c in 0..dim {
                let span = c.saturating_sub(r)..=(c + r).min(dim - 1);
                let count = span.clone().count() as f64;
                let sum: f64 = span.map(|k| f64::from(src[at(line, k)])).sum();
                out[at(line, c)] = (sum / count) as f32;
            }
        }
        out
    };
    let across = sweep(plane, w, &|y, x| y * w + x, h);
    sweep(&across, h, &|x, y| y * w + x, w)
}

fn run(ctx: &GpuContext, plane: &[f32], w: u32, h: u32, r: u32, lanes: u64) -> Vec<f32> {
    let bytes: &[u8] = bytemuck::cast_slice(plane);
    let alloc = if lanes == 2 {
        alloc_plane_vec2
    } else {
        alloc_plane
    };
    let (src, dst) = (alloc(ctx, w, h, "src"), alloc(ctx, w, h, "dst"));
    ctx.queue.write_buffer(&src, 0, bytes);
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes.len() as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx.device.create_command_encoder(&Default::default());
    if lanes == 2 {
        box_blur_vec2_encode(ctx, &mut encoder, &src, &dst, w, h, r);
    } else {
        box_blur_encode(ctx, &mut encoder, &src, &dst, w, h, r);
    }
    encoder.copy_buffer_to_buffer(&dst, 0, &staging, 0, bytes.len() as u64);
    ctx.queue.submit([encoder.finish()]);
    staging
        .slice(..)
        .map_async(wgpu::MapMode::Read, |done| done.unwrap());
    ctx.device.poll(wgpu::Maintain::Wait);
    let mapped = staging.slice(..).get_mapped_range();
    bytemuck::cast_slice(&mapped).to_vec()
}

#[test]
fn blurs_match_the_shrinking_average_at_every_radius() {
    let ctx = GpuContext::new_blocking().expect("GPU required");
    for (w, h) in [(101u32, 70u32), (64, 32), (1, 45), (33, 1)] {
        let n = (w * h) as usize;
        let noise = |i: usize, k: usize| ((i * k) % 1009) as f32 / 1009.0;
        let a: Vec<f32> = (0..n).map(|i| noise(i, 7919)).collect();
        let b: Vec<f32> = (0..n).map(|i| noise(i, 104_729)).collect();
        for r in [1u32, 15, 31, 32, 33, 47, 300] {
            let want = [&a, &b].map(|p| expected(p, w as usize, h as usize, r as usize));
            let scalar = run(&ctx, &a, w, h, r, 1);
            let pairs: Vec<f32> = a.iter().zip(&b).flat_map(|(x, y)| [*x, *y]).collect();
            let packed = run(&ctx, &pairs, w, h, r, 2);
            for i in 0..n {
                for (got, want) in [
                    (scalar[i], want[0][i]),
                    (packed[2 * i], want[0][i]),
                    (packed[2 * i + 1], want[1][i]),
                ] {
                    assert!(
                        (got - want).abs() < 1e-5,
                        "{w}x{h} r{r} at {i}: {got} {want}"
                    );
                }
            }
        }
    }
}
