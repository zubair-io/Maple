use super::cpp_exception;
use crate::diag;
use std::ffi::c_void;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use windows_shell::Win32::System::Diagnostics::Debug::{
    ReadProcessMemory, RtlCaptureStackBackTrace, SetUnhandledExceptionFilter, EXCEPTION_POINTERS,
    EXCEPTION_RECORD, LPTOP_LEVEL_EXCEPTION_FILTER,
};
use windows_shell::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION};
use windows_shell::Win32::System::ProcessStatus::GetMappedFileNameW;
use windows_shell::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId};

const CONTINUE_SEARCH: i32 = 0;
const MAX_FRAMES: usize = 62;
const SIGABRT: i32 = 22;

static REPORTED: AtomicBool = AtomicBool::new(false);
static PREVIOUS: OnceLock<LPTOP_LEVEL_EXCEPTION_FILTER> = OnceLock::new();

extern "C" {
    fn signal(number: i32, handler: extern "C" fn(i32)) -> usize;
}

fn read(address: usize, length: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0; length];
    let mut done = 0;
    // SAFETY: the kernel checks the source range, and `bytes` holds `length` writable bytes.
    unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            bytes.as_mut_ptr().cast(),
            length,
            Some(&mut done),
        )
    }
    .ok()?;
    (done == length).then_some(bytes)
}

/// `module+offset`. Asks the memory manager, not the loader, whose lock a dying process may hold.
fn place(address: usize) -> String {
    let mut region = MEMORY_BASIC_INFORMATION::default();
    let mut name = [0_u16; 512];
    // SAFETY: both calls only query `address` and write within the buffers they are given.
    let length = unsafe {
        VirtualQuery(
            Some(address as *const c_void),
            &mut region,
            mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        );
        GetMappedFileNameW(GetCurrentProcess(), address as *const c_void, &mut name)
    };
    let path = String::from_utf16_lossy(&name[..length as usize]);
    match path.rsplit('\\').next().filter(|file| !file.is_empty()) {
        Some(file) => format!("{file}+{:#x}", address - region.AllocationBase as usize),
        None => format!("{address:#x}"),
    }
}

pub fn stack() -> String {
    let mut frames = [std::ptr::null_mut(); MAX_FRAMES];
    // SAFETY: `frames` has room for the number of addresses its length asks for.
    let count = unsafe { RtlCaptureStackBackTrace(1, &mut frames, None) };
    frames[..count as usize]
        .iter()
        .map(|frame| format!("    {}", place(*frame as usize)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn describe(record: &EXCEPTION_RECORD) -> String {
    let code = record.ExceptionCode.0 as u32;
    let known = (record.NumberParameters as usize).min(record.ExceptionInformation.len());
    let parameters = &record.ExceptionInformation[..known];
    if code != cpp_exception::CODE {
        return format!(
            "exception {code:#x} at {}",
            place(record.ExceptionAddress as usize)
        );
    }
    let thrower = parameters
        .get(3)
        .map_or_else(|| "an unknown module".to_owned(), |image| place(*image));
    let object = cpp_exception::describe(parameters, read)
        .unwrap_or_else(|| "of an unreadable type".to_owned());
    format!("C++ exception from {thrower}: {object}")
}

fn report(what: &str) {
    if REPORTED.swap(true, Ordering::SeqCst) {
        return;
    }
    // SAFETY: takes no arguments and cannot fail.
    let thread = unsafe { GetCurrentThreadId() };
    diag::log_now(&format!("crash on thread {thread}: {what}\n{}", stack()));
}

unsafe extern "system" fn on_exception(pointers: *const EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows passes either null or a record that lives until this filter returns.
    let record = unsafe {
        pointers
            .as_ref()
            .and_then(|pointers| pointers.ExceptionRecord.as_ref())
    };
    report(&record.map_or_else(|| "an unknown exception".to_owned(), describe));
    match PREVIOUS.get().copied().flatten() {
        // SAFETY: the C runtime's own filter, called with the arguments Windows gave this one.
        Some(previous) => unsafe { previous(pointers) },
        None => CONTINUE_SEARCH,
    }
}

extern "C" fn on_abort(_: i32) {
    report("the C runtime was told to abort");
}

pub fn start() {
    // SAFETY: both handlers are plain functions that stay valid for the life of the process.
    unsafe {
        let _ = PREVIOUS.set(SetUnhandledExceptionFilter(Some(on_exception)));
        signal(SIGABRT, on_abort);
    }
}
