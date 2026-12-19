//! Reads a scroll event over the canvas as a zoom or a pan. A Windows precision touchpad
//! whose gestures reach the window as wheel messages (no Direct Manipulation contact)
//! sends lines in fractions of a notch: those pan like a touchpad and zoom smoothly under
//! the pinch's synthesized Ctrl, where a notched mouse wheel zooms on its own.
use std::{
    sync::atomic::{AtomicU8, Ordering},
    time::{Duration, Instant},
};

use gpui::{ScrollDelta, ScrollEvent};

/// AppKit's line-based wheels arrive as lines; the Mac scales them by 8 into points.
pub(crate) const LINE_POINTS: f32 = 8.0;

/// Chromium's Windows wheel scale: a notch of three lines moves 100 points.
const TOUCHPAD_LINE_POINTS: f32 = 100.0 / 3.0;

/// A touchpad's wheel messages can land on a whole notch now and then; within this long
/// of a fractional one they still count as the touchpad.
const TOUCHPAD_HOLD: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Wheel {
    /// Zoom by this normalized delta; positive zooms in.
    Zoom(f32),
    /// Pan by these points.
    Pan(f32, f32),
}

#[derive(Default)]
pub(crate) struct WheelReader {
    touchpad_until: Option<Instant>,
}

impl WheelReader {
    pub(crate) fn read(&mut self, event: &ScrollEvent, now: Instant) -> Wheel {
        let lines = match event.delta {
            ScrollDelta::Pixels(delta) => {
                note_input(Input::SmoothScroll);
                let (x, y) = (f32::from(delta.x), f32::from(delta.y));
                return if zoom_held(event) {
                    Wheel::Zoom(y)
                } else {
                    Wheel::Pan(x, y)
                };
            }
            ScrollDelta::Lines(delta) => delta,
        };
        if cfg!(target_os = "macos") {
            let (x, y) = (lines.x * LINE_POINTS, lines.y * LINE_POINTS);
            return if zoom_held(event) {
                Wheel::Zoom(y)
            } else {
                Wheel::Pan(x, y)
            };
        }
        let fractional = is_fraction_of_a_notch(lines.x, notch_chars())
            || is_fraction_of_a_notch(lines.y, notch_lines(event));
        if fractional {
            self.touchpad_until = Some(now + TOUCHPAD_HOLD);
        }
        let touchpad = self.touchpad_until.is_some_and(|until| now < until);
        note_input(if touchpad {
            Input::TouchpadWheel
        } else {
            Input::NotchedWheel
        });
        if !touchpad || event.modifiers.control {
            Wheel::Zoom(lines.y * LINE_POINTS)
        } else {
            Wheel::Pan(
                lines.x * TOUCHPAD_LINE_POINTS,
                lines.y * TOUCHPAD_LINE_POINTS,
            )
        }
    }
}

/// How gestures reach the canvas, logged when it changes: whether Windows hands a
/// touchpad to Direct Manipulation or sends it as wheel messages differs by machine.
#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Input {
    Pinch = 1,
    SmoothScroll,
    TouchpadWheel,
    NotchedWheel,
}

pub(crate) fn note_input(input: Input) {
    static LAST: AtomicU8 = AtomicU8::new(0);
    if LAST.swap(input as u8, Ordering::Relaxed) == input as u8 {
        return;
    }
    let route = match input {
        Input::Pinch => "pinch events",
        Input::SmoothScroll => "smooth scroll",
        Input::TouchpadWheel => "touchpad wheel messages",
        Input::NotchedWheel => "wheel notches",
    };
    crate::diag::log(format!("canvas input: {route}"));
}

/// ⌘ on the Mac; Ctrl elsewhere (`platform` is the Windows key there).
fn zoom_held(event: &ScrollEvent) -> bool {
    if cfg!(target_os = "macos") {
        event.modifiers.platform
    } else {
        event.modifiers.control
    }
}

/// Lines a notch moves: whole notches arrive as whole multiples of it.
fn is_fraction_of_a_notch(lines: f32, per_notch: f32) -> bool {
    if lines == 0.0 || per_notch <= 0.0 {
        return false;
    }
    let notches = lines / per_notch;
    (notches - notches.round()).abs() > 1.0e-3
}

/// GPUI scales a vertical wheel by the lines setting, or by the characters setting while
/// Shift turns it sideways.
fn notch_lines(event: &ScrollEvent) -> f32 {
    if event.modifiers.shift {
        notch_chars()
    } else {
        system_wheel_setting(WheelSetting::Lines)
    }
}

fn notch_chars() -> f32 {
    system_wheel_setting(WheelSetting::Chars)
}

#[derive(Clone, Copy)]
enum WheelSetting {
    Lines,
    Chars,
}

#[cfg(windows)]
fn system_wheel_setting(setting: WheelSetting) -> f32 {
    use windows_shell::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWHEELSCROLLCHARS, SPI_GETWHEELSCROLLLINES,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let action = match setting {
        WheelSetting::Lines => SPI_GETWHEELSCROLLLINES,
        WheelSetting::Chars => SPI_GETWHEELSCROLLCHARS,
    };
    let mut value: u32 = 3;
    // SAFETY: both actions write one u32 through the pointer.
    let read = unsafe {
        SystemParametersInfoW(
            action,
            0,
            Some(std::ptr::from_mut(&mut value).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    // WHEEL_PAGESCROLL (u32::MAX) scrolls a page per notch; GPUI then reports no fraction.
    if read.is_err() || value == u32::MAX {
        0.0
    } else {
        value as f32
    }
}

#[cfg(not(windows))]
fn system_wheel_setting(_setting: WheelSetting) -> f32 {
    1.0
}

#[cfg(test)]
mod tests;
