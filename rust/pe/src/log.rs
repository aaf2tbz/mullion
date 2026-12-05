//! Messages go to Mullion's logger once the C++ side has given its function (`mullion_rs_set_log`), and to stderr
//! before that.

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Mullion's log levels (src/util/log/log.hpp).
#[repr(u32)]
#[derive(Clone, Copy)]
pub enum Level {
    Trace = 0,
    Debug = 1,
    Info = 2,
    Warn = 3,
    Error = 4,
}

/// `message` is `length` bytes of UTF-8, not NUL-terminated, and the callee's only for the call.
pub type LogFn = unsafe extern "C" fn(level: u32, message: *const u8, length: usize);

static LOG: AtomicUsize = AtomicUsize::new(0);

pub fn log(level: Level, message: fmt::Arguments) {
    let text = message.to_string();
    match LOG.load(Ordering::Acquire) {
        0 => {
            // not eprintln!, which panics (an abort here) when stderr cannot be written
            use std::io::Write;
            let _ = writeln!(std::io::stderr(), "mullion: {text}");
        }
        // SAFETY: the only nonzero values stored are LogFn pointers (mullion_rs_set_log)
        function => unsafe { std::mem::transmute::<usize, LogFn>(function)(level as u32, text.as_ptr(), text.len()) },
    }
}

#[macro_export]
macro_rules! warn {
    ($($arg:tt)*) => { $crate::log::log($crate::log::Level::Warn, format_args!($($arg)*)) };
}

#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => { $crate::log::log($crate::log::Level::Error, format_args!($($arg)*)) };
}

/// Where messages go from now on; `None` (a null pointer) is stderr again.
#[unsafe(no_mangle)]
pub extern "C" fn mullion_rs_set_log(function: Option<LogFn>) {
    LOG.store(function.map_or(0, |function| function as usize), Ordering::Release);
}
