//! Editor canvas spike (#6489): a live `raw-gpu` develop inside a GPUI window, read back each tick.
//!
//! Usage: editor-canvas <raw> [--long-edge 1600] [--ticks 120] [--cpu-ticks 6] [--bench out.json]
//!        [--zero-copy]   (Windows, Linux and macOS)
//!
//! A worker thread owns the GPU session. Each tick moves Exposure, develops,
//! reads the frame back and hands it to the window; the next tick starts only
//! after the window has drawn that frame, so a tick's `present_ms` is the full
//! slider-to-pixels latency through GPUI.
mod canvas;
mod report;
#[cfg(target_os = "linux")]
mod shared_linux;
#[cfg(target_os = "macos")]
mod shared_macos;
#[cfg(target_os = "windows")]
mod shared_windows;
#[cfg(target_os = "linux")]
use shared_linux as shared;
#[cfg(target_os = "macos")]
use shared_macos as shared;
#[cfg(target_os = "windows")]
use shared_windows as shared;

use std::{
    path::PathBuf,
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    time::Instant,
};

use gpui::{
    div, img, point, prelude::*, px, size, App, Bounds, Context, ImageSource, ObjectFit,
    Pixels as Px, RenderImage, TaskExt, Window, WindowBounds, WindowOptions,
};
use image::RgbaImage;
use raw_core::types::adjustment::AdjustmentModel;

use canvas::{Canvas, Frame, Pixels, Source};
use report::{Report, Tick};

struct Arguments {
    raw: PathBuf,
    long_edge: u32,
    ticks: usize,
    cpu_ticks: usize,
    bench: Option<PathBuf>,
    zero_copy: bool,
}

fn arguments() -> Result<Arguments, String> {
    let usage =
        "usage: editor-canvas <raw> [--long-edge N] [--ticks N] [--cpu-ticks N] [--bench out.json] [--zero-copy]";
    let mut items = std::env::args().skip(1);
    let mut raw = None;
    let (mut long_edge, mut ticks, mut cpu_ticks, mut bench) = (1600, 120, 6, None);
    let mut zero_copy = false;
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
            "--zero-copy" => zero_copy = true,
            _ => raw = Some(PathBuf::from(item)),
        }
    }
    Ok(Arguments {
        raw: raw.ok_or(usage)?,
        long_edge,
        ticks,
        cpu_ticks,
        bench,
        zero_copy,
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
        zero_copy: bool,
        fallback: Option<String>,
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
        let mut canvas = Canvas::open(&source, &model, arguments.long_edge, arguments.zero_copy)?;
        let _ = messages.send(Message::Opened {
            adapter: canvas.adapter.clone(),
            open_ms: canvas.open_ms,
            dims: canvas.dims(),
            zero_copy: canvas.zero_copy(),
            fallback: canvas.fallback.clone(),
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

#[derive(Clone)]
enum Shown {
    Image(Arc<RenderImage>),
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    Shared {
        frame: shared::Frame,
        dims: (u32, u32),
    },
}

struct Spike {
    shown: Option<Shown>,
    pending: Option<(Shown, Tick, Instant)>,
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
                zero_copy,
                fallback,
            } => {
                let mode = if zero_copy { "zero-copy" } else { "copy-back" };
                self.status = format!(
                    "{adapter} · {}×{} · {mode} · open {open_ms:.0} ms{}",
                    dims.0,
                    dims.1,
                    fallback
                        .as_ref()
                        .map(|reason| format!(" · zero-copy unavailable: {reason}"))
                        .unwrap_or_default()
                );
                self.report.opened(adapter, open_ms, dims);
                self.report.mode = mode;
                self.report.fallback = fallback;
            }
            Message::Frame { frame, started } => {
                let created = Instant::now();
                let shown = match frame.pixels {
                    Pixels::Bgra(bgra) => {
                        let buffer = RgbaImage::from_raw(frame.width, frame.height, bgra)
                            .expect("frame sized from its texture");
                        Shown::Image(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
                    }
                    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
                    Pixels::Shared(shared) => Shown::Shared {
                        frame: shared,
                        dims: (frame.width, frame.height),
                    },
                };
                let tick = Tick::gpu(frame.times, created.elapsed());
                self.pending = Some((shown, tick, started));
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
        if let Some((shown, mut tick, started)) = self.pending.take() {
            if let Some(Shown::Image(previous)) = self.shown.replace(shown) {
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
            Some(Shown::Image(image)) => img(ImageSource::Render(image))
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
            Some(Shown::Shared { frame, dims }) => gpui::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    shared::paint(window, contain(bounds, dims), frame);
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

/// `ObjectFit::Contain` for a frame painted outside `img`.
#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
fn contain(bounds: Bounds<Px>, dims: (u32, u32)) -> Bounds<Px> {
    let scale = (bounds.size.width / dims.0 as f32).min(bounds.size.height / dims.1 as f32);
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
