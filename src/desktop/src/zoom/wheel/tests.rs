use gpui::{point, px, Modifiers};

use super::*;

fn scroll(delta: ScrollDelta, modifiers: Modifiers) -> ScrollEvent {
    ScrollEvent {
        delta,
        modifiers,
        ..ScrollEvent::default()
    }
}

#[cfg(not(target_os = "macos"))]
fn lines(y: f32) -> ScrollDelta {
    ScrollDelta::Lines(point(0.0, y))
}

fn pixels(y: f32) -> ScrollDelta {
    ScrollDelta::Pixels(point(px(0.0), px(y)))
}

#[test]
fn a_fraction_of_a_notch_is_not_a_notch() {
    assert!(!is_fraction_of_a_notch(3.0, 3.0));
    assert!(!is_fraction_of_a_notch(-6.0, 3.0));
    assert!(!is_fraction_of_a_notch(0.0, 3.0));
    assert!(!is_fraction_of_a_notch(0.4, 0.0));
    assert!(is_fraction_of_a_notch(0.25, 3.0));
    assert!(is_fraction_of_a_notch(-1.0, 3.0));
}

#[test]
fn smooth_scroll_pans_and_zooms_with_the_zoom_key() {
    let mut reader = WheelReader::default();
    let now = Instant::now();
    let zoom_key = if cfg!(target_os = "macos") {
        Modifiers::command()
    } else {
        Modifiers::control()
    };
    assert_eq!(
        reader.read(&scroll(pixels(12.0), Modifiers::default()), now),
        Wheel::Pan(0.0, 12.0)
    );
    assert_eq!(
        reader.read(&scroll(pixels(12.0), zoom_key), now),
        Wheel::Zoom(12.0)
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_notched_wheel_zooms_on_its_own() {
    let mut reader = WheelReader::default();
    let notch = system_wheel_setting(WheelSetting::Lines);
    assert_eq!(
        reader.read(&scroll(lines(notch), Modifiers::default()), Instant::now()),
        Wheel::Zoom(notch * LINE_POINTS)
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn touchpad_wheel_messages_pan_and_ctrl_pinches_zoom() {
    let mut reader = WheelReader::default();
    let notch = system_wheel_setting(WheelSetting::Lines);
    let start = Instant::now();
    assert_eq!(
        reader.read(&scroll(lines(notch * 0.25), Modifiers::default()), start),
        Wheel::Pan(0.0, notch * 0.25 * TOUCHPAD_LINE_POINTS)
    );
    let whole = start + Duration::from_millis(16);
    assert_eq!(
        reader.read(&scroll(lines(notch), Modifiers::default()), whole),
        Wheel::Pan(0.0, notch * TOUCHPAD_LINE_POINTS),
        "a whole notch inside a touchpad gesture still pans"
    );
    assert_eq!(
        reader.read(&scroll(lines(notch * 0.1), Modifiers::control()), whole),
        Wheel::Zoom(notch * 0.1 * LINE_POINTS)
    );
    let later = whole + TOUCHPAD_HOLD;
    assert_eq!(
        reader.read(&scroll(lines(notch), Modifiers::default()), later),
        Wheel::Zoom(notch * LINE_POINTS),
        "a mouse notch after the touchpad has rested zooms again"
    );
}
