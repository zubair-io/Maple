//! The GPU canvas on a real GPU: frames fit the viewport, arrive in BGRA order, the
//! newest request wins, and on macOS drag ticks reach the window without a copy.
//! Skips where the machine has no adapter.
use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

use maple_desktop::{
    editor::{
        canvas::{EditorCanvas, Frame, Phase, Request, Source},
        copy_back::CopyBack,
        cpu::CpuCanvas,
    },
    library::MediaKind,
};
use raw_core::types::adjustment::AdjustmentModel;
use raw_gpu::CancelToken;

const FIXTURE: &str = "../../test-fixtures/batch-transfer/source.dng";

fn source() -> Arc<Source> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    Arc::new(Source::read(&path, MediaKind::Raw).expect("fixture decodes"))
}

/// Software Vulkan (lavapipe on CI) crashes when contexts are created and torn
/// down concurrently (#2336), so the GPU tests take turns.
static GPU: Mutex<()> = Mutex::new(());

fn canvas(source: &Arc<Source>) -> Option<(MutexGuard<'static, ()>, CopyBack)> {
    let turn = GPU.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match CopyBack::open(source.clone()) {
        Ok(canvas) => Some((turn, canvas)),
        Err(error) => {
            eprintln!("no GPU adapter, skipping: {error}");
            None
        }
    }
}

fn request(phase: Phase, generation: u64, exposure: f32) -> Request {
    let model = AdjustmentModel {
        exposure,
        ..AdjustmentModel::default()
    };
    Request {
        model,
        viewport: (640, 480),
        phase,
        generation,
        issued: Instant::now(),
    }
}

fn develop(canvas: &mut dyn EditorCanvas, request: &Request) -> Frame {
    assert!(canvas
        .submit(request, &CancelToken::new())
        .expect("submit succeeds"));
    canvas
        .finished(true)
        .expect("readback succeeds")
        .expect("a frame is ready after waiting")
}

fn bytes(frame: &Frame) -> &[u8] {
    frame
        .pixels
        .image()
        .and_then(|image| image.as_bytes(0))
        .expect("frame has pixels on the CPU")
}

fn mean_bgra(frame: &Frame) -> [f64; 3] {
    let bytes = bytes(frame);
    let pixels = (bytes.len() / 4) as f64;
    let sum = bytes.as_chunks::<4>().0.iter().fold([0u64; 3], |acc, px| {
        [
            acc[0] + u64::from(px[0]),
            acc[1] + u64::from(px[1]),
            acc[2] + u64::from(px[2]),
        ]
    });
    sum.map(|channel| channel as f64 / pixels)
}

#[test]
fn frames_fit_the_viewport_for_each_phase() {
    let source = source();
    let Some((_turn, canvas)) = canvas(&source) else {
        return;
    };
    let mut canvas = canvas.read_back_only();
    let refine = request(Phase::Refine, 1, 0.0);
    let edge = source.viewport_edge(&refine.model, refine.viewport);
    let native = source.display.0.max(source.display.1);
    for phase in [Phase::Fast, Phase::Refine] {
        let frame = develop(&mut canvas, &request(phase, 1, 0.0));
        assert_eq!(frame.phase, phase);
        assert_eq!(
            frame.size.0.max(frame.size.1),
            phase.edge(edge).min(native),
            "{phase:?} long edge"
        );
        assert_eq!(
            bytes(&frame).len(),
            (frame.size.0 * frame.size.1 * 4) as usize
        );
    }
}

/// Frames no window ever draws never release their surfaces; drag ticks still skip
/// the copy, on fresh surfaces. One drag tick per histogram refresh is read back, as
/// are refine frames.
#[cfg(target_os = "macos")]
#[test]
fn drag_ticks_skip_the_copy_but_for_the_histogram() {
    let source = source();
    let Some((_turn, mut canvas)) = canvas(&source) else {
        return;
    };
    let surface = |canvas: &mut CopyBack, generation, phase| {
        develop(canvas, &request(phase, generation, 0.0))
            .pixels
            .image()
            .is_none()
    };
    assert!(
        !surface(&mut canvas, 1, Phase::Fast),
        "the first tick is read back"
    );
    assert!(
        surface(&mut canvas, 2, Phase::Fast),
        "the next one is drawn as is"
    );
    std::thread::sleep(std::time::Duration::from_millis(500));
    let cancel = CancelToken::new();
    for generation in 3..=5 {
        assert!(canvas
            .submit(&request(Phase::Fast, generation, 0.0), &cancel)
            .expect("submit succeeds"));
    }
    let busy_drag = canvas
        .finished(true)
        .expect("readback succeeds")
        .expect("a frame is ready after waiting");
    assert!(
        busy_drag.pixels.image().is_some(),
        "ticks queued behind a histogram read-back do not supersede it"
    );
    assert!(!surface(&mut canvas, 6, Phase::Refine));
    assert!(canvas.draws_surfaces());
    assert!(!CopyBack::open(source.clone())
        .expect("the GPU opened once already")
        .read_back_only()
        .draws_surfaces());
}

#[test]
fn the_gpu_frame_matches_the_cpu_develop_in_bgra_order() {
    let source = source();
    let Some((_turn, mut canvas)) = canvas(&source) else {
        return;
    };
    let warm = AdjustmentModel {
        temperature: 12000.0,
        temperature_seen: true,
        tint: 0.0,
        tint_seen: true,
        ..AdjustmentModel::default()
    };
    let refine = Request {
        model: warm,
        ..request(Phase::Refine, 1, 0.0)
    };
    let gpu = mean_bgra(&develop(&mut canvas, &refine));
    let cpu = mean_bgra(&develop(&mut CpuCanvas::new(source.clone()), &refine));
    assert!(
        cpu[2] > cpu[0] + 20.0,
        "a warm develop is redder than blue: {cpu:?}"
    );
    for (channel, (gpu, cpu)) in gpu.iter().zip(cpu).enumerate() {
        assert!(
            (gpu - cpu).abs() < 6.0,
            "channel {channel}: GPU {gpu:.1} vs CPU {cpu:.1}"
        );
    }
}

#[test]
fn frames_never_go_back_to_an_older_request() {
    let source = source();
    let Some((_turn, mut canvas)) = canvas(&source) else {
        return;
    };
    for generation in 1..=4 {
        let request = request(Phase::Fast, generation, generation as f32 * 0.25);
        assert!(canvas
            .submit(&request, &CancelToken::new())
            .expect("submit succeeds"));
    }
    let delivered: Vec<u64> = std::iter::from_fn(|| {
        canvas
            .finished(true)
            .expect("readback succeeds")
            .map(|frame| frame.generation)
    })
    .collect();
    assert_eq!(delivered.last(), Some(&4), "delivered {delivered:?}");
    assert!(
        delivered.windows(2).all(|pair| pair[0] < pair[1]),
        "delivered {delivered:?}"
    );
}

#[test]
fn rasters_do_not_open_on_the_gpu() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icons/edit.svg");
    let raster = Source {
        raw: None,
        bytes: Arc::new(std::fs::read(path).expect("asset reads")),
        ext: "svg".into(),
        display: (24, 24),
    };
    assert!(CopyBack::open(Arc::new(raster)).is_err());
}

/// A sharp frame's pixel at `(x, y)`, as BGR.
fn pixel(frame: &Frame, x: u32, y: u32) -> [i32; 3] {
    let bytes = bytes(frame);
    let at = ((y * frame.size.0 + x) * 4) as usize;
    [0, 1, 2].map(|channel| i32::from(bytes[at + channel]))
}

#[test]
fn a_cropped_frame_shows_exactly_the_crop_of_the_uncropped_photo() {
    let source = source();
    let Some((_turn, mut canvas)) = canvas(&source) else {
        return;
    };
    let (width, height) = source.display;
    let full = develop(
        &mut canvas,
        &Request {
            viewport: (width, height),
            ..request(Phase::Refine, 1, 0.0)
        },
    );
    assert_eq!(full.size, (width, height));
    let left = width / 6;
    let crop = raw_core::types::Crop {
        left: left as f32 / width as f32,
        right: (width - left) as f32 / width as f32,
        ..raw_core::types::Crop::IDENTITY
    };
    let cropped = develop(
        &mut canvas,
        &Request {
            model: AdjustmentModel {
                crop,
                ..AdjustmentModel::default()
            },
            viewport: (width, height),
            ..request(Phase::Refine, 2, 0.0)
        },
    );
    assert_eq!(cropped.size, (width - 2 * left, height), "the crop, 1:1");
    let column = |frame: &Frame, x: u32| -> f64 {
        (0..frame.size.1)
            .map(|y| pixel(frame, x, y).iter().sum::<i32>() as f64)
            .sum::<f64>()
            / f64::from(frame.size.1)
    };
    let mismatch = |offset: u32| -> f64 {
        (0..cropped.size.0)
            .map(|x| (column(&cropped, x) - column(&full, x + offset)).abs())
            .sum()
    };
    let shown = (0..=2 * left)
        .min_by(|a, b| mismatch(*a).total_cmp(&mismatch(*b)))
        .expect("offsets to try");
    assert_eq!(shown, left, "the frame starts at the crop's left edge");
    let worst = (0..cropped.size.1)
        .flat_map(|y| (0..cropped.size.0).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let (shown, source) = (pixel(&cropped, x, y), pixel(&full, x + left, y));
            (0..3).map(move |channel| (shown[channel] - source[channel]).abs())
        })
        .max()
        .unwrap_or(0);
    assert!(
        worst <= 2,
        "the crop's pixels differ by up to {worst} levels"
    );
}
