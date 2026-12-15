//! Editor canvas spike (#6489): a live `raw-gpu` develop inside a GPUI window, read back each tick.
//!
//! Usage: editor-canvas <raw> [--long-edge 1600] [--ticks 120] [--cpu-ticks 6] [--bench out.json]
//!
//! A worker thread owns the GPU session. Each tick moves Exposure, develops,
//! reads the frame back and hands it to the window; the next tick starts only
//! after the window has drawn that frame, so a tick's `present_ms` is the full
//! slider-to-pixels latency through GPUI.
mod canvas;
mod report;

use std::{
    path::PathBuf,
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    time::Instant,
};

use gpui::{
    div, img, prelude::*, px, size, App, Bounds, Context, ImageSource, ObjectFit, RenderImage,
    TaskExt, Window, WindowBounds, WindowOptions,
};
use image::RgbaImage;
use raw_core::types::adjustment::AdjustmentModel;

use canvas::{Canvas, Frame, Source};
use report::{Report, Tick};

struct Arguments {
    raw: PathBuf,
    long_edge: u32,
    ticks: usize,
    cpu_ticks: usize,
    bench: Option<PathBuf>,
}

fn arguments() -> Result<Arguments, String> {
    let usage =
        "usage: editor-canvas <raw> [--long-edge N] [--ticks N] [--cpu-ticks N] [--bench out.json]";
    let mut items = std::env::args().skip(1);
    let mut raw = None;
    let (mut long_edge, mut ticks, mut cpu_ticks, mut bench) = (1600, 120, 6, None);
    let number = |value: Option<String>| -> Result<usize, String> {
        value
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| usage.to_owned())
    };
    while let Some(item) = items.next() {
        match item.as_str() {
            "--long-edge" => long_edge = number(items.next())? as u32,
            "--ticks" => ticks = number(items.next())?,
            "--cpu-ticks" => cpu_ticks = number(items.next())?,
            "--bench" => bench = items.next().map(PathBuf::from),
            _ => raw = Some(PathBuf::from(item)),
        }
    }
    Ok(Arguments {
        raw: raw.ok_or(usage)?,
        long_edge,
        ticks,
        cpu_ticks,
        bench,
    })
}

/// A sweep from −2 EV to +2 EV and back, like a slider drag.
fn exposure(tick: usize, ticks: usize) -> f32 {
    let phase = tick as f32 / ticks.max(1) as f32;
    let triangle = 1.0 - (2.0 * phase - 1.0).abs();
    -2.0 + 4.0 * triangle
}

enum Message {
    Opened {
        adapter: String,
        open_ms: f64,
        dims: (u32, u32),
    },
    Frame {
        frame: Frame,
        started: Instant,
    },
    Finished {
        cpu: Vec<Tick>,
    },
    Failed(String),
}

fn worker(arguments: &Arguments, messages: Sender<Message>, drawn: Receiver<()>) {
    let run = || -> Result<Vec<Tick>, String> {
        let source = Source::open(&arguments.raw)?;
        let mut model = AdjustmentModel::default();
        let mut canvas = Canvas::open(&source, &model, arguments.long_edge)?;
        let _ = messages.send(Message::Opened {
            adapter: canvas.adapter.clone(),
            open_ms: canvas.open_ms,
            dims: canvas.dims(),
        });
        for tick in 0..arguments.ticks {
            model.exposure = exposure(tick, arguments.ticks);
            let started = Instant::now();
            let frame = canvas.tick(&model)?;
            if messages.send(Message::Frame { frame, started }).is_err() || drawn.recv().is_err() {
                return Ok(Vec::new());
            }
        }
        drop(canvas);
        (0..arguments.cpu_ticks)
            .map(|tick| {
                model.exposure = exposure(tick, arguments.cpu_ticks);
                let started = Instant::now();
                canvas::cpu_tick(&source, &model, arguments.long_edge)
                    .map(|frame| Tick::cpu(frame.times, started.elapsed()))
            })
            .collect()
    };
    let _ = messages.send(match run() {
        Ok(cpu) => Message::Finished { cpu },
        Err(error) => Message::Failed(error),
    });
}

struct Spike {
    shown: Option<Arc<RenderImage>>,
    pending: Option<(Arc<RenderImage>, Tick, Instant)>,
    drawn: Sender<()>,
    report: Report,
    bench: Option<PathBuf>,
    status: String,
}

impl Spike {
    fn receive(&mut self, message: Message, window: &mut Window, cx: &mut Context<Self>) {
        match message {
            Message::Opened {
                adapter,
                open_ms,
                dims,
            } => {
                self.status = format!("{adapter} · {}×{} · open {open_ms:.0} ms", dims.0, dims.1);
                self.report.opened(adapter, open_ms, dims);
            }
            Message::Frame { frame, started } => {
                let created = Instant::now();
                let buffer = RgbaImage::from_raw(frame.width, frame.height, frame.bgra)
                    .expect("frame sized from its texture");
                let image = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
                let tick = Tick::gpu(frame.times, created.elapsed());
                self.pending = Some((image, tick, started));
            }
            Message::Finished { cpu } => {
                self.report.cpu = cpu;
                self.finish(cx);
            }
            Message::Failed(error) => {
                eprintln!("editor-canvas: {error}");
                self.status = error;
                self.report.error = Some(self.status.clone());
                self.finish(cx);
            }
        }
        window.refresh();
        cx.notify();
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        let Some(out) = self.bench.as_ref() else {
            return;
        };
        if let Err(error) = self.report.write(out) {
            eprintln!("editor-canvas: could not write {}: {error}", out.display());
        }
        cx.quit();
    }
}

impl Render for Spike {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((image, mut tick, started)) = self.pending.take() {
            if let Some(previous) = self.shown.replace(image) {
                let _ = window.drop_image(previous);
            }
            // Timed once the frame that paints this image has been drawn and presented.
            window.on_next_frame({
                let drawn = self.drawn.clone();
                let spike = cx.entity().downgrade();
                move |_, cx| {
                    tick.present_ms = started.elapsed().as_secs_f64() * 1000.0;
                    let _ = spike.update(cx, |spike, _| spike.report.gpu.push(tick));
                    let _ = drawn.send(());
                }
            });
        }
        let canvas = match self.shown.clone() {
            Some(image) => img(ImageSource::Render(image))
                .size_full()
                .object_fit(ObjectFit::Contain)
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

fn main() {
    let arguments = match arguments() {
        Ok(arguments) => arguments,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    gpui_platform::application().run(move |cx: &mut App| {
        let (messages, inbox) = mpsc::channel();
        let (drawn, drawn_inbox) = mpsc::channel();
        let report = Report::new(&arguments.raw, arguments.long_edge);
        let bench = arguments.bench.clone();
        std::thread::spawn(move || worker(&arguments, messages, drawn_inbox));
        let bounds = Bounds::centered(None, size(px(1440.0), px(960.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let (forward, mut forwarded) = futures::channel::mpsc::unbounded();
                std::thread::spawn(move || {
                    for message in inbox {
                        if forward.unbounded_send(message).is_err() {
                            break;
                        }
                    }
                });
                cx.spawn_in(window, async move |this, cx| {
                    use futures::StreamExt;
                    while let Some(message) = forwarded.next().await {
                        let delivered = this.update_in(cx, |this: &mut Spike, window, cx| {
                            this.receive(message, window, cx)
                        });
                        if delivered.is_err() {
                            break;
                        }
                    }
                })
                .detach();
                Spike {
                    shown: None,
                    pending: None,
                    drawn,
                    report,
                    bench,
                    status: "Opening…".into(),
                }
            })
        });
        opened.detach_and_log_err(cx);
        cx.activate(true);
    });
}
