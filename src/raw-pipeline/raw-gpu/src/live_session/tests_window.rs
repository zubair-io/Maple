//! #6933: the chain over a cut of the frame gives the whole frame's pixels.
//! Each case also runs without the cut's place, or without its margin, to
//! show that the comparison would catch either going missing.
use super::*;
use crate::full_chain::oracle::{scene_linear_rgba, Case};
use crate::FrameWindow;
use raw_core::pipeline::{scene_linear_chain_window_reach_px, ChainWindow};
use raw_core::types::{AdjustmentModel, LocalAdjustment, PartialAdjustments, Point2};

const FRAME: (u32, u32) = (1200, 1000);
/// The shown part: x, y, width, height.
const SHOWN: (u32, u32, u32, u32) = (500, 420, 80, 60);
/// Largest difference from the whole frame, in 8-bit levels.
const TOLERANCE: f32 = 0.05;
/// What a missing place or margin must exceed.
const VISIBLE: f32 = 1.0;

struct Step {
    name: &'static str,
    model: AdjustmentModel,
    needs_place: bool,
    needs_margin: bool,
}

fn film_stock() -> String {
    raw_core::portra400::stocks::id(1).unwrap().into()
}

fn steps() -> Vec<Step> {
    let off = || AdjustmentModel {
        sharpen_amount: 0.0,
        nr_color: 0.0,
        ..Default::default()
    };
    let layers = |adjustments: PartialAdjustments| {
        vec![
            LocalAdjustment::radial(
                Point2::new(0.45, 0.5),
                Point2::new(0.12, 0.2),
                adjustments.clone(),
            ),
            LocalAdjustment::linear(Point2::new(0.2, 0.3), Point2::new(0.7, 0.8), adjustments),
        ]
    };
    let point = PartialAdjustments {
        exposure: Some(1.2),
        ..Default::default()
    };
    let detail = PartialAdjustments {
        clarity: Some(60.0),
        sharpness: Some(60.0),
        ..point.clone()
    };
    let step = |name, needs_place, needs_margin, model| Step {
        name,
        model,
        needs_place,
        needs_margin,
    };
    #[rustfmt::skip]
    let steps = vec![
        step("vignette", true, false, AdjustmentModel { vignette_amount: -80.0, ..off() }),
        step("grain", true, false, AdjustmentModel { grain_amount: 70.0, ..off() }),
        step("film stock grain", true, false, AdjustmentModel { film_look: film_stock(), film_strength: 100.0, film_grain: 100.0, ..off() }),
        step("masks", true, false, AdjustmentModel { local_adjustments: layers(point), ..off() }),
        step("mask detail", true, true, AdjustmentModel { local_adjustments: layers(detail.clone()), ..off() }),
        step("highlights and shadows", true, true, AdjustmentModel { highlights: -80.0, shadows: 70.0, ..off() }),
        step("clarity", false, true, AdjustmentModel { clarity: 70.0, ..off() }),
        step("texture", false, true, AdjustmentModel { texture: 90.0, ..off() }),
        step("sharpening", false, true, AdjustmentModel { sharpen_amount: 120.0, sharpen_radius: 3.0, ..off() }),
        step("luminance noise", false, true, AdjustmentModel { nr_luminance: 80.0, ..off() }),
        step("colour noise", false, true, AdjustmentModel { nr_color: 80.0, ..off() }),
        step("all", true, true, AdjustmentModel {
            vignette_amount: -60.0,
            grain_amount: 40.0,
            highlights: -70.0,
            shadows: 60.0,
            clarity: 40.0,
            texture: 30.0,
            nr_luminance: 30.0,
            defringe_purple_amount: 10.0,
            exposure: 0.3,
            local_adjustments: layers(detail),
            ..Default::default()
        }),
    ];
    steps
}

fn render(
    ctx: &GpuContext,
    pixels: &[f32],
    dims: (u32, u32),
    inputs: &FullChainInputs<'_>,
) -> Vec<f32> {
    let session = LiveSession::new(ctx, pixels, dims.0, dims.1).unwrap();
    let index = session
        .render_chain_to_f32(ctx, inputs, &CancelToken::new())
        .unwrap()
        .unwrap();
    let bytes = session.image.byte_len();
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("window-test-readback"),
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx.device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(&session.ping_pong[index], 0, &staging, 0, bytes);
    ctx.queue.submit(Some(encoder.finish()));
    pollster::block_on(limits::map_f32_readback(ctx, &staging)).unwrap()
}

/// Largest difference over the shown part between the whole frame's render
/// and one of the frame cut at `margin` around it, told its place or not.
fn difference(
    ctx: &GpuContext,
    frame: &[f32],
    whole: &[f32],
    mut inputs: FullChainInputs<'_>,
    margin: u32,
    placed: bool,
) -> f32 {
    let (x, y, w, h) = SHOWN;
    let (x0, y0) = (x.saturating_sub(margin), y.saturating_sub(margin));
    let size = (
        (x + w + margin).min(FRAME.0) - x0,
        (y + h + margin).min(FRAME.1) - y0,
    );
    let at = |x: u32, y: u32, width: u32| ((y * width + x) * 4) as usize;
    let cut: Vec<f32> = (y0..y0 + size.1)
        .flat_map(|row| &frame[at(x0, row, FRAME.0)..][..size.0 as usize * 4])
        .copied()
        .collect();
    if placed {
        inputs.window = Some(FrameWindow {
            origin: (x0, y0),
            frame: FRAME,
        });
        inputs.nr_grid_origin = [x0 as i32, y0 as i32];
    }
    let part = render(ctx, &cut, size, &inputs);
    let mut worst = 0.0_f32;
    for row in y..y + h {
        for column in x..x + w {
            let a = &part[at(column - x0, row - y0, size.0)..][..3];
            let b = &whole[at(column, row, FRAME.0)..][..3];
            for (a, b) in a.iter().zip(b) {
                worst = worst.max((a.clamp(0.0, 1.0) - b.clamp(0.0, 1.0)).abs() * 255.0);
            }
        }
    }
    worst
}

/// Scenes whose surroundings differ from the shown part: the parity scene as
/// it is, with a bright area left of the part and a dark one right of it, and
/// a mid-grey step at the part's edges. Each filter shows a missing margin
/// clearly on at least one of them.
fn scenes() -> [Vec<f32>; 3] {
    let even = scene_linear_rgba(FRAME.0 as usize, FRAME.1 as usize);
    let surrounded = |mut frame: Vec<f32>, left: f32, right: f32| {
        for (index, pixel) in frame.chunks_exact_mut(4).enumerate() {
            let x = index as u32 % FRAME.0;
            let gain = match x {
                _ if x < SHOWN.0 => left,
                _ if x >= SHOWN.0 + SHOWN.2 => right,
                _ => continue,
            };
            pixel[..3].iter_mut().for_each(|value| *value *= gain);
        }
        frame
    };
    let grey = [0.18, 0.18, 0.18, 1.0].repeat((FRAME.0 * FRAME.1) as usize);
    let edged = surrounded(even.clone(), 6.0, 0.1);
    [even, edged, surrounded(grey, 1.6, 0.5)]
}

fn check(orientation: u32) {
    let ctx = GpuContext::new_blocking().unwrap();
    let scenes = scenes();
    let full = ChainWindow {
        x: 0,
        y: 0,
        full_width: FRAME.0,
        full_height: FRAME.1,
    };
    for step in steps() {
        let name = step.name;
        let margin = scene_linear_chain_window_reach_px(&step.model, full);
        let case = Case {
            model: step.model,
            capture: None,
            curve: None,
            lut: raw_core::view::auto_profile::lut::ColorLut::identity(2),
            wb_method: raw_core::types::WbMethod::Cat16,
            film_lut: None,
            film_strength: 0.0,
        };
        let room = SHOWN.0.min(SHOWN.1);
        assert!(margin < room, "{name}: the frame leaves nothing to cut");
        let (mut right, mut unplaced, mut bare) = (0.0_f32, 0.0_f32, 0.0_f32);
        for frame in &scenes {
            let inputs = || FullChainInputs {
                mask_orientation: orientation,
                ..case.gpu_inputs_for(frame)
            };
            let whole = render(&ctx, frame, FRAME, &inputs());
            let compare =
                |margin, placed| difference(&ctx, frame, &whole, inputs(), margin, placed);
            right = right.max(compare(margin, true));
            unplaced = unplaced.max(compare(margin, false));
            bare = bare.max(compare(0, true));
        }
        assert!(right <= TOLERANCE, "{name}: {right} levels off the frame");
        assert!(
            !step.needs_place || unplaced > VISIBLE,
            "{name}: no place, yet only {unplaced} off"
        );
        assert!(
            !step.needs_margin || bare > VISIBLE,
            "{name}: no margin, yet only {bare} off"
        );
    }
}

#[test]
fn a_cut_renders_the_frames_own_pixels() {
    check(1);
}

#[test]
fn a_cut_of_a_turned_photo_renders_the_frames_own_pixels() {
    check(6);
}
