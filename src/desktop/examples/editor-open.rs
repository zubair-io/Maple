//! Times opening a photo in the editor, step by step, as the editor does it: read the
//! file and decode the RAW, render the first frame sharp, take a drag tick before the
//! fast session is warm, warm it, then take ticks on it. `MAPLE_PROFILE=1` adds the
//! decode's stage timings.
//!
//! Usage: editor-open <raw> [--viewport 2400x1600] [--png out-folder]
//!
//! With `--png`, writes the sharp GPU frame and the CPU develop of the same request
//! (`gpu.png`, `cpu.png`) for comparing them.
use std::{path::PathBuf, sync::Arc, time::Instant};

use maple_desktop::editor::{canvas::Frame, cpu::CpuCanvas};
use maple_desktop::{
    editor::{
        canvas::{EditorCanvas, Phase, Request, Source},
        copy_back::CopyBack,
    },
    library::MediaKind,
};
use raw_core::types::adjustment::AdjustmentModel;

/// Writes a frame's BGRA rows as an RGB PNG.
fn save(frame: &Frame, path: &std::path::Path) -> Result<(), String> {
    let bgra = frame
        .pixels
        .image()
        .and_then(|image| image.as_bytes(0))
        .ok_or("frame has no pixels on the CPU")?;
    let rgb = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[blue, green, red, _]| [red, green, blue])
        .collect();
    image::RgbImage::from_raw(frame.size.0, frame.size.1, rgb)
        .ok_or("frame size")?
        .save(path)
        .map_err(|error| error.to_string())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let raw = PathBuf::from(
        args.next()
            .ok_or("usage: editor-open <raw> [--viewport WxH]")?,
    );
    let mut viewport = (2400u32, 1600u32);
    let mut png: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        if arg == "--png" {
            png = args.next().map(PathBuf::from);
        } else if arg == "--viewport" {
            let value = args.next().ok_or("--viewport WxH")?;
            let (w, h) = value.split_once('x').ok_or("--viewport WxH")?;
            viewport = (
                w.parse().map_err(|_| "width")?,
                h.parse().map_err(|_| "height")?,
            );
        }
    }
    let started = Instant::now();
    let lap = |label: &str, from: Instant| {
        eprintln!(
            "{label:>28}: {:>7.1} ms",
            from.elapsed().as_secs_f64() * 1e3
        )
    };
    let t = Instant::now();
    let source = Arc::new(Source::read(&raw, MediaKind::Raw)?);
    lap("read + decode", t);
    eprintln!(
        "{:>28}: {}x{}",
        "display", source.display.0, source.display.1
    );
    let t = Instant::now();
    let mut canvas = CopyBack::open(source.clone())?;
    lap("GPU context", t);
    let model = AdjustmentModel::default();
    let request = |phase| Request {
        model: model.clone(),
        viewport,
        phase,
        generation: 1,
        issued: Instant::now(),
    };
    let frame = |canvas: &mut CopyBack, label: &str, phase| -> Result<(), String> {
        let t = Instant::now();
        canvas.submit(&request(phase), &raw_gpu::CancelToken::new())?;
        let frame = canvas.finished(true)?.ok_or("no frame")?;
        lap(&format!("{label} {}x{}", frame.size.0, frame.size.1), t);
        Ok(())
    };
    frame(&mut canvas, "first frame (sharp)", Phase::Refine)?;
    eprintln!(
        "{:>28}: {:>7.1} ms",
        "photo on screen",
        started.elapsed().as_secs_f64() * 1e3
    );
    frame(&mut canvas, "tick before warm", Phase::Fast)?;
    let t = Instant::now();
    canvas.warm(&request(Phase::Fast), &raw_gpu::CancelToken::new())?;
    lap("warm (idle)", t);
    frame(&mut canvas, "tick", Phase::Fast)?;
    frame(&mut canvas, "refine", Phase::Refine)?;
    lap("total", started);
    if let Some(folder) = png {
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let mut cpu = CpuCanvas::new(source.clone());
        for (name, canvas) in [
            ("gpu.png", &mut canvas as &mut dyn EditorCanvas),
            ("cpu.png", &mut cpu as &mut dyn EditorCanvas),
        ] {
            canvas.submit(&request(Phase::Refine), &raw_gpu::CancelToken::new())?;
            let frame = canvas.finished(true)?.ok_or("no frame")?;
            save(&frame, &folder.join(name))?;
        }
    }
    Ok(())
}
