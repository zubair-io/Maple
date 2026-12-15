//! Times opening a photo in the editor, step by step, as the editor does it: read the
//! file and decode the RAW, render the first frame sharp, take a drag tick before the
//! fast session is warm, warm it, then take ticks on it. `MAPLE_PROFILE=1` adds the
//! decode's stage timings.
//!
//! Usage: editor-open <raw> [--viewport 2400x1600]
use std::{path::PathBuf, sync::Arc, time::Instant};

use maple_desktop::{
    editor::{
        canvas::{EditorCanvas, Phase, Request, Source},
        copy_back::CopyBack,
    },
    library::MediaKind,
};
use raw_core::types::adjustment::AdjustmentModel;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let raw = PathBuf::from(
        args.next()
            .ok_or("usage: editor-open <raw> [--viewport WxH]")?,
    );
    let mut viewport = (2400u32, 1600u32);
    while let Some(arg) = args.next() {
        if arg == "--viewport" {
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
    Ok(())
}
