//! Times the editor's production canvas (#6517) in a real GPUI window: the GPU
//! backend behind `EditorCanvas`, driven by the editor's render worker. On macOS drag
//! ticks reach the window as surfaces without a copy (#6533); `--copy-back` reads
//! every frame back instead, for comparison.
//!
//! Usage: editor-bench <raw> [--long-edge 1600] [--bursts 6] [--burst 20] [--cpu-ticks 4] [--copy-back] [--bench out.json]
//!
//! Each burst posts one Exposure tick per drawn frame, as a slider drag does, then
//! stops until the refine frame lands. A tick's `present_ms` runs from posting the
//! edit to the window having drawn its frame: the full slider-to-pixels latency. A
//! refine frame is timed from the moment its pass starts, after the 150 ms debounce;
//! `received_ms` is when the frame reached the UI thread, before GPUI uploads it;
//! `paint_ms` is the UI thread's first paint of the frame, which includes that upload.
mod report;

use std::{
    cell::Cell,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    canvas, div, point, prelude::*, px, size, App, Bounds, Context, TaskExt, Window, WindowBounds,
    WindowOptions,
};
use maple_desktop::{
    editor::{
        canvas::{EditorCanvas, Frame, Phase, Pixels, Request, Source},
        copy_back::CopyBack,
        cpu::CpuCanvas,
        render::{Delivered, Renderer},
    },
    library::MediaKind,
};
use raw_core::types::adjustment::AdjustmentModel;

use report::{Report, Tick};

struct Arguments {
    raw: PathBuf,
    long_edge: u32,
    bursts: usize,
    burst: usize,
    cpu_ticks: usize,
    copy_back: bool,
    bench: Option<PathBuf>,
}

fn arguments() -> Result<Arguments, String> {
    let usage = "usage: editor-bench <raw> [--long-edge N] [--bursts N] [--burst N] [--cpu-ticks N] [--copy-back] [--bench out.json]";
    let mut items = std::env::args().skip(1);
    let mut raw = None;
    let (mut long_edge, mut bursts, mut burst, mut cpu_ticks, mut bench) = (1600, 6, 20, 4, None);
    let mut copy_back = false;
    let number = |value: Option<String>| -> Result<usize, String> {
        value
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| usage.to_owned())
    };
    while let Some(item) = items.next() {
        match item.as_str() {
            "--long-edge" => long_edge = number(items.next())? as u32,
            "--bursts" => bursts = number(items.next())?,
            "--burst" => burst = number(items.next())?,
            "--cpu-ticks" => cpu_ticks = number(items.next())?,
            "--bench" => bench = items.next().map(PathBuf::from),
            "--copy-back" => copy_back = true,
            _ => raw = Some(PathBuf::from(item)),
        }
    }
    Ok(Arguments {
        raw: raw.ok_or(usage)?,
        long_edge,
        bursts,
        burst,
        cpu_ticks,
        copy_back,
        bench,
    })
}

/// A sweep from −2 EV to +2 EV and back, like a slider drag.
fn exposure(tick: usize, ticks: usize) -> f32 {
    let phase = tick as f32 / ticks.max(1) as f32;
    -2.0 + 4.0 * (1.0 - (2.0 * phase - 1.0).abs())
}

fn request(model: &AdjustmentModel, edge: u32, generation: u64) -> Request {
    Request {
        model: model.clone(),
        viewport: (edge, edge),
        phase: Phase::Fast,
        generation,
        issued: Instant::now(),
    }
}

/// The CPU fallback's ticks, outside the window: one synchronous develop each.
fn cpu_ticks(source: Arc<Source>, arguments: &Arguments) -> Result<Vec<Tick>, String> {
    let mut canvas = CpuCanvas::new(source);
    (0..arguments.cpu_ticks)
        .map(|tick| {
            let model = AdjustmentModel {
                exposure: exposure(tick, arguments.cpu_ticks),
                ..AdjustmentModel::default()
            };
            let request = Request {
                phase: Phase::Refine,
                ..request(&model, arguments.long_edge, tick as u64)
            };
            canvas.submit(&request, &raw_gpu::CancelToken::new())?;
            let frame = canvas
                .finished(true)?
                .ok_or("The CPU develop produced no frame")?;
            let developed = request.issued.elapsed();
            Ok(Tick::of(&frame, developed, developed))
        })
        .collect()
}

struct Bench {
    arguments: Arguments,
    renderer: Option<Renderer>,
    shown: Option<(Pixels, (u32, u32))>,
    pending: Option<(Frame, Duration)>,
    /// The shown frame's first paint, in ms; later repaints reuse its upload.
    painted: Rc<Cell<Option<f64>>>,
    model: AdjustmentModel,
    tick: usize,
    report: Report,
    status: String,
}

impl Bench {
    fn total_ticks(&self) -> usize {
        self.arguments.bursts * self.arguments.burst
    }

    fn post_next(&mut self) {
        let Some(renderer) = self.renderer.as_ref() else {
            return;
        };
        self.model.exposure = exposure(self.tick, self.total_ticks());
        self.tick += 1;
        renderer.post(request(
            &self.model,
            self.arguments.long_edge,
            self.tick as u64,
        ));
    }

    fn receive(&mut self, delivered: Delivered, window: &mut Window, cx: &mut Context<Self>) {
        match delivered {
            Delivered::Frame(frame) => {
                self.status = format!(
                    "{} · {:?} {}×{} · tick {}",
                    self.report.adapter, frame.phase, frame.size.0, frame.size.1, self.tick
                );
                let received = frame.issued.elapsed();
                self.pending = Some((frame, received));
            }
            Delivered::Failed(error) => {
                eprintln!("editor-bench: {error}");
                self.report.error = Some(error.clone());
                self.status = error;
                self.finish(cx);
            }
        }
        window.refresh();
        cx.notify();
    }

    /// After a frame is drawn: the next tick of the burst, or, once the burst's
    /// refine frame is up, the next burst.
    fn drawn(&mut self, frame_phase: Phase, cx: &mut Context<Self>) {
        let in_burst = !self.tick.is_multiple_of(self.arguments.burst);
        let burst_done = !in_burst && frame_phase == Phase::Refine;
        if self.tick >= self.total_ticks() && frame_phase == Phase::Refine {
            self.finish(cx);
        } else if in_burst || burst_done || self.tick == 0 {
            self.post_next();
        }
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        self.renderer = None;
        let Some(out) = self.arguments.bench.clone() else {
            return;
        };
        let source = match Source::read(&self.arguments.raw, MediaKind::Raw) {
            Ok(source) => Arc::new(source),
            Err(error) => {
                self.report.error = Some(error);
                return;
            }
        };
        match cpu_ticks(source, &self.arguments) {
            Ok(ticks) => self.report.cpu = ticks,
            Err(error) => self.report.error = Some(error),
        }
        if let Err(error) = self.report.write(&out) {
            eprintln!("editor-bench: could not write {}: {error}", out.display());
        }
        cx.quit();
    }
}

impl Render for Bench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((frame, received)) = self.pending.take() {
            self.painted.set(None);
            let replaced = self.shown.replace((frame.pixels.clone(), frame.size));
            if let Some(previous) = replaced.and_then(|(pixels, _)| pixels.into_image()) {
                let _ = window.drop_image(previous);
            }
            let bench = cx.entity().downgrade();
            let painted = self.painted.clone();
            window.on_next_frame(move |_, cx| {
                let mut tick = Tick::of(&frame, received, frame.issued.elapsed());
                tick.paint_ms = painted.get();
                let _ = bench.update(cx, |bench, cx| {
                    bench.report.ticks.push(tick);
                    bench.drawn(frame.phase, cx);
                });
            });
        }
        let painted = self.painted.clone();
        let canvas = match self.shown.clone() {
            Some((pixels, dims)) => canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let started = Instant::now();
                    let fitted = contain(bounds, dims);
                    match &pixels {
                        Pixels::Image(image) => {
                            let corners = gpui::Corners::default();
                            let _ = window.paint_image(
                                fitted,
                                fitted,
                                corners,
                                image.clone(),
                                0,
                                false,
                            );
                        }
                        #[cfg(target_os = "macos")]
                        Pixels::Surface(surface) => surface.paint(window, fitted),
                    }
                    if painted.get().is_none() {
                        painted.set(Some(started.elapsed().as_secs_f64() * 1000.0));
                    }
                },
            )
            .size_full()
            .into_any_element(),
            None => div().into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(gpui::rgb(0x1b1917))
            .text_color(gpui::rgb(0xeeeae4))
            .child(
                div()
                    .p(px(8.0))
                    .text_size(px(13.0))
                    .child(self.status.clone()),
            )
            .child(div().flex_1().min_h_0().child(canvas))
    }
}

/// `ObjectFit::Contain` for a `dims`-sized frame.
fn contain(bounds: Bounds<gpui::Pixels>, dims: (u32, u32)) -> Bounds<gpui::Pixels> {
    let scale =
        (bounds.size.width / dims.0.max(1) as f32).min(bounds.size.height / dims.1.max(1) as f32);
    let fitted = size(dims.0 as f32 * scale, dims.1 as f32 * scale);
    Bounds {
        origin: point(
            bounds.origin.x + (bounds.size.width - fitted.width) / 2.0,
            bounds.origin.y + (bounds.size.height - fitted.height) / 2.0,
        ),
        size: fitted,
    }
}

fn main() {
    let arguments = match arguments() {
        Ok(arguments) => arguments,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    gpui_platform::application().run(move |cx: &mut App| {
        let opened = Instant::now();
        let source = match Source::read(&arguments.raw, MediaKind::Raw) {
            Ok(source) => Arc::new(source),
            Err(error) => {
                eprintln!("editor-bench: {error}");
                std::process::exit(1);
            }
        };
        let gpu = match CopyBack::open(source) {
            Ok(gpu) if arguments.copy_back => gpu.read_back_only(),
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!("editor-bench: no GPU canvas: {error}");
                std::process::exit(1);
            }
        };
        let mut report = Report::new(&arguments.raw, arguments.long_edge);
        report.adapter = gpu.adapter().to_owned();
        report.decode_ms = opened.elapsed().as_secs_f64() * 1000.0;
        let bounds = Bounds::centered(None, size(px(1440.0), px(960.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let window = cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let (delivered, mut inbox) = futures::channel::mpsc::unbounded();
                let renderer = Renderer::start(
                    move || Ok(Box::new(gpu) as Box<dyn EditorCanvas>),
                    move |frame| delivered.unbounded_send(frame).is_ok(),
                );
                cx.spawn_in(window, async move |this, cx| {
                    use futures::StreamExt;
                    while let Some(frame) = inbox.next().await {
                        let received = this.update_in(cx, |this: &mut Bench, window, cx| {
                            this.receive(frame, window, cx)
                        });
                        if received.is_err() {
                            break;
                        }
                    }
                })
                .detach();
                let mut bench = Bench {
                    arguments,
                    renderer: Some(renderer),
                    shown: None,
                    pending: None,
                    painted: Rc::default(),
                    model: AdjustmentModel::default(),
                    tick: 0,
                    report,
                    status: "Developing…".into(),
                };
                bench.post_next();
                bench
            })
        });
        window.detach_and_log_err(cx);
        cx.activate(true);
    });
}
