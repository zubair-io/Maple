// A release build on Windows is a window app: no console opens behind it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::{
    borrow::Cow,
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui::{
    point, px, size, App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions,
};
use maple_desktop::{
    app::Browser,
    commands, diag,
    icons::Icons,
    probe::Probe,
    settings::{settings_folder, SettingsStore},
    window_color,
};

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Regular.ttf"),
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Light.ttf"),
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Bold.ttf"),
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Black.ttf"),
];
const DEFAULT_SCROLL_SPEED: f32 = 3000.0;

struct Arguments {
    folder: Option<PathBuf>,
    bench: Option<PathBuf>,
    speed: f32,
}

fn arguments() -> Result<Arguments, String> {
    let mut parsed = Arguments {
        folder: None,
        bench: None,
        speed: DEFAULT_SCROLL_SPEED,
    };
    let mut items = std::env::args_os().skip(1);
    while let Some(item) = items.next() {
        match item.to_str() {
            Some("--bench") => parsed.bench = items.next().map(PathBuf::from),
            Some("--scroll-speed") => {
                parsed.speed = items
                    .next()
                    .and_then(|value| value.to_str()?.parse().ok())
                    .ok_or("--scroll-speed takes pixels per second")?;
            }
            _ => {
                let given = PathBuf::from(item);
                parsed.folder = Some(std::path::absolute(&given).unwrap_or(given));
            }
        }
    }
    if parsed.bench.is_some() && parsed.folder.is_none() {
        return Err(
            "usage: maple-desktop <folder or photo> [--bench out.json] [--scroll-speed px/s]"
                .into(),
        );
    }
    Ok(parsed)
}

// A window app has no console of its own, so one started from a terminal borrows that terminal's
// for its usage error and diagnostics.
#[cfg(all(windows, not(debug_assertions)))]
fn borrow_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    const PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: AttachConsole takes no pointers; failing (no parent console) leaves the process as it was.
    unsafe {
        AttachConsole(PARENT_PROCESS);
    }
}

fn main() {
    #[cfg(all(windows, not(debug_assertions)))]
    borrow_parent_console();
    let launched = Instant::now();
    env_logger::init();
    diag::start(maple_desktop::settings::cache_folder());
    let arguments = match arguments() {
        Ok(arguments) => arguments,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    let _workers = maple_desktop::editor::render::WorkersDone(Duration::from_secs(2));
    gpui_platform::application()
        .with_assets(Icons)
        .run(move |cx: &mut App| {
            let fonts = FONTS.iter().map(|font| Cow::Borrowed(*font)).collect();
            if let Err(error) = cx.text_system().add_fonts(fonts) {
                diag::log(format!("could not load Lato: {error}"));
            }
            commands::bind_keys(cx);
            if cfg!(target_os = "macos") {
                cx.set_menus(commands::native_menus());
            }
            cx.on_app_quit(|_| async { diag::flush() }).detach();
            if arguments.bench.is_none() {
                maple_desktop::open_with::register();
            }
            let probe = arguments
                .bench
                .clone()
                .map(|out| Probe::new(launched, out, arguments.speed));
            let folder = arguments.folder.clone();
            // A benchmark run neither reads nor rewrites the user's settings.
            let settings = probe
                .is_none()
                .then(settings_folder)
                .flatten()
                .map(|folder| SettingsStore::in_folder(&folder));
            let bounds = Bounds::centered(None, size(px(1440.0), px(900.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Library \u{2014} All".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(point(px(18.0), px(18.0))),
                    }),
                    app_id: Some("app.justmaple.aperture".into()),
                    ..Default::default()
                },
                move |window, cx| {
                    window_color::tag_srgb(window);
                    cx.new(|cx| {
                        let mut browser = Browser::new(probe, settings, window, cx);
                        maple_desktop::touch::listen(window, cx);
                        match folder.or_else(|| browser.last_folder()) {
                            Some(photo) if photo.is_file() => {
                                browser.open_photo(&photo, window, cx)
                            }
                            Some(folder) => browser.open(&folder, window, cx),
                            None => {}
                        }
                        browser.offer_interrupted_export(cx);
                        browser.offer_interrupted_paste(cx);
                        browser
                    })
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
