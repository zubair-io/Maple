//! Writes what ended the app to `maple.log`: a Rust panic on every platform and, on Windows,
//! any exception nothing caught, such as a C++ one thrown on a graphics driver's own thread.
//! Windows blames `Maple.exe` for those, because the C runtime linked into it ends the process.
#[cfg_attr(not(windows), allow(dead_code))]
mod cpp_exception;
#[cfg(windows)]
mod windows;

use crate::diag;
use std::panic::PanicHookInfo;

fn message(panic: &PanicHookInfo<'_>) -> String {
    let payload = panic.payload();
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no message".to_owned())
}

#[cfg(windows)]
fn stack() -> String {
    windows::stack()
}

#[cfg(not(windows))]
fn stack() -> String {
    std::backtrace::Backtrace::force_capture().to_string()
}

fn log_panic(panic: &PanicHookInfo<'_>) {
    let thread = std::thread::current();
    let place = panic
        .location()
        .map(ToString::to_string)
        .unwrap_or_else(|| "an unknown place".to_owned());
    diag::log_now(&format!(
        "panic on thread {:?} at {place}: {}\n{}",
        thread.name().unwrap_or("unnamed"),
        message(panic),
        stack()
    ));
}

/// Call once, after [`diag::start`].
pub fn start() {
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        print(panic);
        log_panic(panic);
    }));
    #[cfg(windows)]
    windows::start();
}
