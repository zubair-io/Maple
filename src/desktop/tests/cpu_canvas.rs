//! The processor canvas: a RAW's drag ticks reuse the opened photo's work and land on
//! the same pixels as a fresh develop; a raster's stay small.
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use maple_desktop::{
    editor::{
        canvas::{EditorCanvas, Frame, Phase, Request, Source},
        cpu::CpuCanvas,
    },
    library::MediaKind,
};
use raw_core::types::adjustment::AdjustmentModel;
use raw_gpu::CancelToken;

const FIXTURE: &str = "../../test-fixtures/batch-transfer/source.dng";

fn request(phase: Phase, exposure: f32) -> Request {
    Request {
        model: AdjustmentModel {
            exposure,
            ..AdjustmentModel::default()
        },
        viewport: (640, 480),
        phase,
        generation: 1,
        issued: Instant::now(),
    }
}

fn develop(canvas: &mut CpuCanvas, phase: Phase, exposure: f32) -> Frame {
    assert!(canvas
        .submit(&request(phase, exposure), &CancelToken::new())
        .expect("develops"));
    canvas
        .finished(true)
        .expect("hands over")
        .expect("a frame is ready")
}

fn pixels(frame: &Frame) -> &[u8] {
    frame
        .pixels
        .image()
        .and_then(|image| image.as_bytes(0))
        .expect("the processor's frame has pixels")
}

#[test]
fn a_raw_drag_tick_matches_a_fresh_sharp_develop() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    let source = Arc::new(Source::read(&path, MediaKind::Raw).expect("fixture decodes"));
    let fresh = develop(&mut CpuCanvas::new(source.clone()), Phase::Refine, 0.8);
    let mut canvas = CpuCanvas::new(source);
    let opened = develop(&mut canvas, Phase::Refine, 0.0);
    let tick = develop(&mut canvas, Phase::Fast, 0.8);
    assert_eq!(tick.phase, Phase::Fast);
    assert_eq!(tick.size, fresh.size);
    assert!(
        pixels(&tick) == pixels(&fresh),
        "the tick differs from a fresh develop"
    );
    assert!(
        pixels(&tick) != pixels(&opened),
        "the edit changes the photo"
    );
}

#[test]
fn a_tick_superseded_while_it_develops_is_still_handed_over() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    let source = Arc::new(Source::read(&path, MediaKind::Raw).expect("fixture decodes"));
    let mut canvas = CpuCanvas::new(source);
    let superseded = CancelToken::new();
    // The newer request has to land mid-develop, so a miss tries again.
    let handed_over = (0..50).any(|_| {
        let cancel = CancelToken::new();
        let posted = cancel.clone();
        let newer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1));
            posted.cancel();
        });
        let submitted = canvas
            .submit(&request(Phase::Refine, 0.5), &cancel)
            .expect("develops");
        let mid_develop = cancel.is_cancelled();
        newer.join().expect("cancels");
        submitted && mid_develop && canvas.finished(true).expect("hands over").is_some()
    });
    assert!(handed_over);
    superseded.cancel();
    assert!(!canvas
        .submit(&request(Phase::Fast, 0.6), &superseded)
        .expect("a request cancelled before it starts is skipped"));
}

#[test]
fn a_raster_drag_tick_stays_half_size() {
    let folder = tempfile::tempdir().expect("temp folder");
    let path = folder.path().join("photo.png");
    image::RgbImage::from_pixel(800, 600, image::Rgb([90, 120, 150]))
        .save(&path)
        .expect("the photo is written");
    let source = Arc::new(Source::read(&path, MediaKind::Raster).expect("raster reads"));
    let mut canvas = CpuCanvas::new(source);
    assert_eq!(develop(&mut canvas, Phase::Refine, 0.0).size, (640, 480));
    assert_eq!(develop(&mut canvas, Phase::Fast, 0.5).size, (320, 240));
}
