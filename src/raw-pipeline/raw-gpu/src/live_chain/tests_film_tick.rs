use super::*;
use crate::{CancelToken, LiveSession};
use std::time::Instant;

#[test]
#[ignore = "Metal/WebGPU timing depends on hardware and load"]
fn film_slider_tick() {
    let ctx = GpuContext::new_blocking().expect("adapter");
    eprintln!("Film adapter {:?}", ctx.adapter.get_info());
    let cancel = CancelToken::new();
    for (w, h) in [(1732, 1155), (3840, 2160)] {
        measure(&ctx, &cancel, w, h, scene_linear_rgba(w, h));
    }
}

#[test]
#[ignore = "requires the reference 100 MP DNG and a hardware GPU"]
fn film_reference_tick() {
    use raw_core::pipeline::{develop_scene_linear_sized_from_raw_with_quality, RenderQuality};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../test-fixtures/raws/dji-mavic3pro-100mp.dng");
    let raw = raw_core::decode::decode(&path).unwrap();
    let ctx = GpuContext::new_blocking().expect("adapter");
    eprintln!(
        "Film reference {}x{} {:?}",
        raw.width,
        raw.height,
        ctx.adapter.get_info()
    );
    for edge in [1732, 3840] {
        let scene = develop_scene_linear_sized_from_raw_with_quality(
            &raw,
            &noop_model(),
            RenderQuality::Full,
            edge,
        )
        .unwrap();
        let pixels = scene
            .pixels
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 1.])
            .collect();
        measure(
            &ctx,
            &CancelToken::new(),
            scene.width as usize,
            scene.height as usize,
            pixels,
        );
    }
}

fn measure(ctx: &GpuContext, cancel: &CancelToken, w: usize, h: usize, pixels: Vec<f32>) {
    let session = LiveSession::new(ctx, &pixels, w as u32, h as u32).unwrap();
    for id in std::iter::once("").chain(raw_core::portra400::stocks::IDS) {
        let mut case = neutral_case();
        case.model.film_look = id.into();
        case.model.film_strength = 100.;
        let mut inputs = case.gpu_inputs_for(&pixels);
        let tick = |inputs: &FullChainInputs| {
            let start = Instant::now();
            assert!(session
                .render_chain_to_f32(ctx, inputs, cancel)
                .unwrap()
                .is_some());
            ctx.device.poll(wgpu::Maintain::Wait);
            start.elapsed().as_secs_f64() * 1000.
        };
        tick(&inputs);
        let before = ctx.frame_pool.borrow().alloc_count();
        let mut times = [0.; 21];
        for (i, t) in times.iter_mut().enumerate() {
            if let Some(view) = &mut inputs.portra {
                view.grain_gain = 1.7 + i as f32 * 0.01;
            }
            *t = tick(&inputs);
        }
        assert_eq!(ctx.frame_pool.borrow().alloc_count(), before, "{id}");
        times.sort_by(f64::total_cmp);
        eprintln!(
            "{w}x{h} {id} median {:.3} ms p95 {:.3} ms",
            times[10], times[19]
        );
    }
}
