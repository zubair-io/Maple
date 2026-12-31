// A release build on Windows is a window app: no console opens behind it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::{
    borrow::Cow,
    path::PathBuf,
    time::{Duration, Instant},
};

use futures::StreamExt;
use gpui::{
    point, px, size, App, AppContext, AsyncApp, Bounds, Entity, Task, TaskExt, TitlebarOptions,
    Window, WindowBounds, WindowHandle, WindowOptions,
};
use maple_desktop::{
    app::Browser,
    commands, diag,
    icons::Icons,
    open_with,
    probe::Probe,
    settings::{settings_folder, SettingsStore},
};

const FONTS: [&[u8]; 5] = [
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Regular.ttf"),
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Light.ttf"),
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Bold.ttf"),
    include_bytes!("../../apple/Maple/Resources/Fonts/Lato-Black.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
];
const DEFAULT_SCROLL_SPEED: f32 = 3000.0;

struct Arguments {
    folder: Option<PathBuf>,
    bench: Option<PathBuf>,
    speed: f32,
    snap: Option<PathBuf>,
    tree: Option<PathBuf>,
    script: Option<PathBuf>,
    size: Option<String>,
    scale: Option<f32>,
}

const USAGE: &str =
    "usage: maple-desktop <folder or photo> [--bench out.json] [--scroll-speed px/s]\n       \
     maple-desktop [folder or photo] [--snap out.png] [--tree out.json] [--script steps.json] \
     [--size 1440x900] [--scale 1]";

fn arguments() -> Result<Arguments, String> {
    let mut parsed = Arguments {
        folder: None,
        bench: None,
        speed: DEFAULT_SCROLL_SPEED,
        snap: None,
        tree: None,
        script: None,
        size: None,
        scale: None,
    };
    let mut items = std::env::args_os().skip(1);
    while let Some(item) = items.next() {
        let mut path = || items.next().map(PathBuf::from);
        match item.to_str() {
            Some("--bench") => parsed.bench = path(),
            Some("--snap") => parsed.snap = path(),
            Some("--tree") => parsed.tree = path(),
            Some("--script") => parsed.script = path(),
            Some("--size") => parsed.size = path().map(|size| size.display().to_string()),
            Some("--scale") => {
                parsed.scale = Some(
                    path()
                        .and_then(|value| value.to_str()?.parse().ok())
                        .ok_or("--scale takes a number, such as 1 or 2")?,
                );
            }
            Some("--scroll-speed") => {
                parsed.speed = path()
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
        return Err(USAGE.into());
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

/// `--diagnose` reports on the installation and exits before anything is logged or cached.
#[cfg(target_os = "linux")]
fn diagnose_if_asked() {
    use maple_desktop::diagnose;
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--diagnose")) {
        return;
    }
    let findings = diagnose::run();
    print!("{}", diagnose::render(&findings));
    let problem = findings
        .iter()
        .any(|finding| finding.status == diagnose::Status::Problem);
    std::process::exit(i32::from(problem));
}

fn main() {
    #[cfg(all(windows, not(debug_assertions)))]
    borrow_parent_console();
    #[cfg(target_os = "linux")]
    diagnose_if_asked();
    let launched = Instant::now();
    env_logger::init();
    diag::start(maple_desktop::settings::cache_folder());
    maple_desktop::crash::start();
    let arguments = match arguments() {
        Ok(arguments) => arguments,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    let workers = maple_desktop::editor::render::WorkersDone(Duration::from_secs(2));
    if headless_wanted(&arguments) {
        let code = run_headless(arguments);
        drop(workers);
        std::process::exit(code);
    }
    // Finder hands over files before the window exists, so they wait here until it does.
    let (finder_urls, mut finder_opened) = futures::channel::mpsc::unbounded();
    let application = gpui_platform::application().with_assets(Icons);
    application.on_open_urls(move |urls| {
        let _ = finder_urls.unbounded_send(urls);
    });
    // macOS keeps the app running with no window; the Dock icon brings the library back.
    application.on_reopen(|cx| {
        if cx.windows().is_empty() {
            open_library(None, None, cx).detach_and_log_err(cx);
        }
    });
    application.run(move |cx: &mut App| {
        start(cx);
        cx.on_app_quit(|_| async { diag::flush() }).detach();
        if arguments.bench.is_none() {
            maple_desktop::open_with::register();
        }
        let probe = arguments
            .bench
            .clone()
            .map(|out| Probe::new(launched, out, arguments.speed));
        let opening = open_library(probe, arguments.folder.clone(), cx);
        cx.spawn(async move |cx| {
            let mut library = opening.await.ok();
            while let Some(urls) = finder_opened.next().await {
                let paths = open_with::finder_paths(&urls);
                let open = |library: WindowHandle<Browser>, cx: &mut AsyncApp| {
                    library
                        .update(cx, |browser, window, cx| {
                            browser.open_external(&paths, window, cx)
                        })
                        .is_ok()
                };
                if library.is_some_and(|library| open(library, cx)) {
                    continue;
                }
                library = cx.update(|cx| {
                    cx.windows()
                        .into_iter()
                        .find_map(|window| window.downcast::<Browser>())
                });
                if library.is_some_and(|library| open(library, cx)) {
                    continue;
                }
                let folder = paths.first().cloned();
                library = cx.update(|cx| open_library(None, folder, cx)).await.ok();
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// Opens the library window. Only the first window can carry a benchmark probe.
fn open_library(
    probe: Option<Probe>,
    folder: Option<PathBuf>,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<Browser>>> {
    // A benchmark run neither reads nor rewrites the user's settings.
    let settings = probe
        .is_none()
        .then(settings_folder)
        .flatten()
        .map(|folder| SettingsStore::in_folder(&folder));
    let bounds = Bounds::centered(None, size(px(1440.0), px(900.0)), cx);
    let opening = cx.open_window(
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
        move |window, cx| browser(probe, settings, folder, Host::Window, window, cx),
    );
    cx.spawn(async move |_| {
        opening.await.inspect_err(|error| {
            diag::log(format!("could not open the window: {error}"));
        })
    })
}

fn start(cx: &mut App) {
    transit_gpui::init(cx);
    let fonts = FONTS.iter().map(|font| Cow::Borrowed(*font)).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        diag::log(format!("could not load Lato: {error}"));
    }
    commands::bind_keys(cx);
    if cfg!(target_os = "macos") {
        cx.set_menus(commands::native_menus());
    }
}

/// A headless window has no native handle whose touches could be read, and must not offer
/// (or, on Escape, discard) the user's interrupted export or paste.
#[derive(PartialEq)]
enum Host {
    Window,
    #[cfg_attr(not(feature = "headless"), allow(dead_code))]
    Headless,
}

fn browser(
    probe: Option<Probe>,
    settings: Option<SettingsStore>,
    folder: Option<PathBuf>,
    host: Host,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Browser> {
    cx.new(|cx| {
        let mut browser = Browser::new(probe, settings, window, cx);
        if host == Host::Window {
            maple_desktop::touch::listen(window, cx);
        }
        match folder.or_else(|| browser.last_folder()) {
            Some(photo) if photo.is_file() => browser.open_photo(&photo, window, cx),
            Some(folder) => browser.open(&folder, window, cx),
            None => {}
        }
        if host == Host::Window {
            browser.offer_interrupted_export(cx);
            browser.offer_interrupted_paste(cx);
        }
        browser
    })
}

fn headless_wanted(arguments: &Arguments) -> bool {
    arguments.snap.is_some()
        || arguments.tree.is_some()
        || arguments.script.is_some()
        || arguments.size.is_some()
        || arguments.scale.is_some()
}

/// A headless run reads and writes none of the user's settings, so it opens the folder it
/// is given and nothing else, unless `MAPLE_SETTINGS_DIR` names a folder of its own.
#[cfg(feature = "headless")]
fn run_headless(arguments: Arguments) -> i32 {
    use maple_desktop::headless;

    let Some(window_size) = headless::parse_size(arguments.size.as_deref().unwrap_or("1440x900"))
    else {
        eprintln!("--size takes width x height in points, such as 1440x900");
        return 2;
    };
    let request = headless::Request {
        snap: arguments.snap,
        tree: arguments.tree,
        script: arguments.script,
        size: window_size,
        scale: arguments.scale.unwrap_or(1.0),
    };
    let folder = arguments.folder;
    let settings = std::env::var_os("MAPLE_SETTINGS_DIR")
        .map(|folder| SettingsStore::in_folder(&PathBuf::from(folder)));
    match headless::run(request, start, move |window, cx| {
        browser(None, settings, folder, Host::Headless, window, cx)
    }) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

#[cfg(not(feature = "headless"))]
fn run_headless(_arguments: Arguments) -> i32 {
    eprintln!("--snap, --tree and --script need a build with `--features headless`");
    2
}
