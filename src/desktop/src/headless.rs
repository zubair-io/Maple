//! The shell without a display: `--snap`, `--tree` and `--script` open the app in GPUI's
//! headless platform, play a script of clicks, keys and scrolls, and write the window as a
//! PNG and its accessibility tree as JSON. A check needs no X server, compositor or screen
//! recording, and a script finds controls by their accessible names, not by coordinates.
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    point, px, size, AnyWindowHandle, App, Entity, HeadlessAppContext, KeyUpEvent, Keystroke,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput,
    Point, ScrollDelta, ScrollEvent, Size, TouchPhase, Window,
};
use serde::Deserialize;

use crate::{app::Browser, icons::Icons};

/// A frame at 60 Hz: the step both the real and the simulated clock advance between frames.
const FRAME: Duration = Duration::from_millis(16);
/// The window counts as settled once this long passes with no frame drawn. Thumbnails decode
/// on worker threads, so a short lull between two deliveries must not end the wait.
const QUIET: Duration = Duration::from_millis(1000);
const SETTLE_LIMIT: Duration = Duration::from_secs(30);

pub struct Request {
    pub snap: Option<PathBuf>,
    pub tree: Option<PathBuf>,
    pub script: Option<PathBuf>,
    pub size: Size<Pixels>,
    pub scale: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    /// Clicks the centre of the first control whose accessible name is this.
    Click(String),
    /// Double-clicks the centre of the first control whose accessible name is this.
    DoubleClick(String),
    /// Clicks a point in window coordinates.
    ClickAt([f32; 2]),
    /// A key or chord in GPUI's notation, such as `ctrl-i` or `escape`.
    Key(String),
    /// Types text into the focused field.
    Type(String),
    /// Scrolls by `by` pixels at the point `at`.
    Scroll {
        by: [f32; 2],
        at: [f32; 2],
    },
    /// Presses the left button at `from`, drags to `to` and holds it there. The next click
    /// lets go.
    Hold {
        from: [f32; 2],
        to: [f32; 2],
    },
    /// Lets the app run this many milliseconds, then waits for it to settle.
    Wait(u64),
    Snap(PathBuf),
    Tree(PathBuf),
}

/// Runs the request to the end; the error names the step that failed.
pub fn run(
    request: Request,
    start: impl FnOnce(&mut App),
    open: impl FnOnce(&mut Window, &mut App) -> Entity<Browser>,
) -> Result<(), String> {
    let steps = match &request.script {
        Some(path) => read_script(path)?,
        None => Vec::new(),
    };
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::bench_text_system(),
        Arc::new(Icons),
        gpui_platform::current_headless_renderer,
    );
    cx.allow_parking();
    cx.update(start);
    let window: AnyWindowHandle = cx
        .open_window(request.size, open)
        .map_err(|error| format!("the window did not open: {error}"))?
        .into();
    if request.scale != 2.0 {
        cx.simulate_window_scale_factor_change(window, request.scale);
    }
    cx.simulate_accessibility_activation(window);
    settle(&mut cx, window);
    for (index, step) in steps.iter().enumerate() {
        play(&mut cx, window, step)
            .map_err(|error| format!("script step {}: {error}", index + 1))?;
        settle(&mut cx, window);
    }
    if let Some(path) = &request.tree {
        write_tree(&mut cx, window, path)?;
    }
    if let Some(path) = &request.snap {
        write_snap(&mut cx, window, path)?;
    }
    Ok(())
}

fn read_script(path: &Path) -> Result<Vec<Step>, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Draws frames on a running clock until none has been asked for in [`QUIET`].
fn settle(cx: &mut HeadlessAppContext, window: AnyWindowHandle) {
    let began = Instant::now();
    let mut last_frame = Instant::now();
    while last_frame.elapsed() < QUIET && began.elapsed() < SETTLE_LIMIT {
        cx.run_until_parked();
        if cx.simulate_scheduled_frame(window) {
            last_frame = Instant::now();
        }
        std::thread::sleep(FRAME);
        cx.advance_clock(FRAME);
    }
}

fn play(cx: &mut HeadlessAppContext, window: AnyWindowHandle, step: &Step) -> Result<(), String> {
    match step {
        Step::Click(name) => {
            let centre = named_centre(cx, window, name)?;
            click(cx, window, centre, 1)
        }
        Step::DoubleClick(name) => {
            let centre = named_centre(cx, window, name)?;
            click(cx, window, centre, 1)?;
            click(cx, window, centre, 2)
        }
        Step::ClickAt([x, y]) => click(cx, window, point(px(*x), px(*y)), 1),
        Step::Key(chord) => press(cx, window, chord),
        Step::Type(text) => text
            .chars()
            .try_for_each(|character| press(cx, window, &character.to_string())),
        Step::Scroll { by, at } => send(
            cx,
            window,
            PlatformInput::Scroll(ScrollEvent {
                position: point(px(at[0]), px(at[1])),
                delta: ScrollDelta::Pixels(point(px(by[0]), px(by[1]))),
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
                ..Default::default()
            }),
        ),
        Step::Hold { from, to } => {
            let modifiers = Modifiers::default();
            send(
                cx,
                window,
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: point(px(from[0]), px(from[1])),
                    modifiers,
                    click_count: 1,
                    first_mouse: false,
                }),
            )?;
            send(
                cx,
                window,
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: point(px(to[0]), px(to[1])),
                    pressed_button: Some(MouseButton::Left),
                    modifiers,
                }),
            )
        }
        Step::Wait(milliseconds) => {
            let until = Instant::now() + Duration::from_millis(*milliseconds);
            while Instant::now() < until {
                cx.run_until_parked();
                cx.simulate_scheduled_frame(window);
                std::thread::sleep(FRAME);
                cx.advance_clock(FRAME);
            }
            Ok(())
        }
        Step::Snap(path) => write_snap(cx, window, path),
        Step::Tree(path) => write_tree(cx, window, path),
    }
}

fn press(cx: &mut HeadlessAppContext, window: AnyWindowHandle, chord: &str) -> Result<(), String> {
    let os = cx.update(|cx| cx.platform_info().os);
    let keystroke = Keystroke::parse_with_os(chord, os).map_err(|error| error.to_string())?;
    let released = keystroke.clone();
    dispatch(cx, window, |window, cx| {
        window.dispatch_keystroke(keystroke, cx);
    })?;
    // Slider keys save their undo step and the compare key lets go on release.
    send(
        cx,
        window,
        PlatformInput::KeyUp(KeyUpEvent {
            keystroke: released,
        }),
    )
}

fn click(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    position: Point<Pixels>,
    click_count: usize,
) -> Result<(), String> {
    let modifiers = Modifiers::default();
    send(
        cx,
        window,
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers,
        }),
    )?;
    send(
        cx,
        window,
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers,
            click_count,
            first_mouse: false,
        }),
    )?;
    send(
        cx,
        window,
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers,
            click_count,
        }),
    )
}

fn send(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    input: PlatformInput,
) -> Result<(), String> {
    dispatch(cx, window, |window, cx| {
        window.dispatch_event(input, cx);
    })
}

fn dispatch(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    action: impl FnOnce(&mut Window, &mut App),
) -> Result<(), String> {
    cx.update_window(window, |_, window, cx| action(window, cx))
        .map_err(|error| format!("the window is gone: {error}"))?;
    cx.run_until_parked();
    cx.simulate_scheduled_frame(window);
    Ok(())
}

fn tree_json(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> Result<String, String> {
    cx.update_window(window, |_, window, _| window.debug_a11y_tree_json())
        .map_err(|error| format!("the window is gone: {error}"))?
        .ok_or_else(|| "no accessibility tree was built".to_string())
}

fn write_tree(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    path: &Path,
) -> Result<(), String> {
    let json = tree_json(cx, window)?;
    std::fs::write(path, json).map_err(|error| format!("{}: {error}", path.display()))
}

fn write_snap(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    path: &Path,
) -> Result<(), String> {
    let image = cx
        .capture_screenshot(window)
        .map_err(|error| format!("this platform has no headless renderer: {error}"))?;
    image
        .save(path)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// The centre, in window coordinates, of the first node named `name`. The tree's bounds
/// are device pixels.
fn named_centre(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    name: &str,
) -> Result<Point<Pixels>, String> {
    let json = tree_json(cx, window)?;
    centre_of(&json, name).ok_or_else(|| format!("no control is named \"{name}\""))
}

fn centre_of(json: &str, name: &str) -> Option<Point<Pixels>> {
    let tree: serde_json::Value = serde_json::from_str(json).ok()?;
    let scale = tree["frame"]["scale_factor"].as_f64().unwrap_or(1.0);
    let bounds = tree["nodes"].as_object()?.values().find_map(|node| {
        let aria = &node["aria"];
        (aria["label"].as_str() == Some(name)).then(|| aria["bounds"].as_array().cloned())?
    })?;
    let edge = |index: usize| bounds.get(index).and_then(serde_json::Value::as_f64);
    let x = (edge(0)? + edge(2)?) / 2.0 / scale;
    let y = (edge(1)? + edge(3)?) / 2.0 / scale;
    Some(point(px(x as f32), px(y as f32)))
}

pub fn parse_size(text: &str) -> Option<Size<Pixels>> {
    let (width, height) = text.split_once('x')?;
    Some(size(px(width.parse().ok()?), px(height.parse().ok()?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_control_is_found_by_its_centre() {
        let tree = r#"{"frame":{"scale_factor":2.0},"nodes":{
            "a":{"aria":{"role":"Button","label":"Edit","bounds":[100.0,40.0,200.0,80.0]}},
            "b":{"aria":{"role":"Button","label":"Close"}}}}"#;
        assert_eq!(centre_of(tree, "Edit"), Some(point(px(75.0), px(30.0))));
        assert_eq!(centre_of(tree, "Close"), None);
        assert_eq!(centre_of(tree, "More"), None);
    }

    #[test]
    fn a_script_reads_each_kind_of_step() {
        let steps: Vec<Step> = serde_json::from_str(
            r#"[{"click":"Edit"},{"double_click":"photo.dng"},{"click_at":[10,20]},
                {"key":"ctrl-i"},{"type":"maple"},{"scroll":{"by":[0,-600],"at":[700,400]}},
                {"wait":250},{"snap":"a.png"},{"tree":"a.json"}]"#,
        )
        .expect("the script parses");
        assert_eq!(steps.len(), 9);
        assert!(serde_json::from_str::<Vec<Step>>(r#"[{"press":"Edit"}]"#).is_err());
    }

    #[test]
    fn a_size_reads_as_width_by_height() {
        assert_eq!(parse_size("1440x900"), Some(size(px(1440.0), px(900.0))));
        assert_eq!(parse_size("1440"), None);
    }
}
