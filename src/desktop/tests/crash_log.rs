//! Ends a copy of this test program in the ways Maple can end, and reads what `maple.log` kept.
use maple_desktop::{crash, diag};
use std::path::PathBuf;
use std::process::Command;

const FOLDER: &str = "MAPLE_CRASH_TEST_FOLDER";

fn start_logging() {
    let folder = std::env::var_os(FOLDER).expect("run through the tests below");
    diag::start(Some(PathBuf::from(folder)));
    crash::start();
    diag::log("last line before the crash");
}

fn log_after(crashing: &str) -> String {
    let folder = tempfile::tempdir().expect("a folder for the log");
    let ended = Command::new(std::env::current_exe().expect("this program's path"))
        .args(["--exact", crashing, "--ignored", "--nocapture"])
        .env(FOLDER, folder.path())
        .output()
        .expect("the copy starts");
    assert!(!ended.status.success(), "{crashing} should end badly");
    std::fs::read_to_string(folder.path().join("maple.log")).expect("a log")
}

#[test]
#[ignore = "crashes on purpose"]
fn panic_on_a_named_thread() {
    start_logging();
    std::thread::Builder::new()
        .name("maple-test-worker".into())
        .spawn(|| panic!("no pixels"))
        .expect("a thread")
        .join()
        .expect("fails, as the thread panicked");
}

#[test]
fn a_panic_leaves_its_thread_place_and_message() {
    let log = log_after("panic_on_a_named_thread");
    assert!(log.contains("last line before the crash"), "{log}");
    assert!(
        log.contains("panic on thread \"maple-test-worker\" at "),
        "{log}"
    );
    assert!(log.contains("crash_log.rs:"), "{log}");
    assert!(log.contains("no pixels"), "{log}");
}

#[cfg(windows)]
mod foreign_thread {
    use super::{log_after, start_logging};
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateThread(
            security: *const c_void,
            stack: usize,
            run: unsafe extern "system-unwind" fn(*mut c_void) -> u32,
            argument: *mut c_void,
            flags: u32,
            id: *mut u32,
        ) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    }

    unsafe extern "system-unwind" fn throw(_: *mut c_void) -> u32 {
        std::panic::resume_unwind(Box::new("thrown past every handler"))
    }

    #[test]
    #[ignore = "crashes on purpose"]
    fn uncaught_on_a_foreign_thread() {
        start_logging();
        // SAFETY: `throw` ignores its argument, and the handle is valid when it is waited on.
        unsafe {
            let thread = CreateThread(
                std::ptr::null(),
                0,
                throw,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            );
            WaitForSingleObject(thread, 60_000);
        }
    }

    /// A Rust panic is an MSVC C++ exception, so one that leaves a thread Rust did not start
    /// ends the process just as an exception from a graphics driver's own thread would.
    #[test]
    fn an_uncaught_exception_leaves_its_type_module_and_stack() {
        let log = log_after("foreign_thread::uncaught_on_a_foreign_thread");
        assert!(log.contains("last line before the crash"), "{log}");
        assert!(log.contains("C++ exception from crash_log"), "{log}");
        assert!(log.contains("rust_panic"), "{log}");
        assert!(log.contains("ntdll.dll+0x"), "{log}");
        assert_eq!(log.matches("crash on thread").count(), 1, "{log}");
    }
}
