//! What the rest of this crate takes for granted of Rust's standard library inside winemetal.dll, a DLL Wine loads
//! as a builtin: the heap, threads, locks, and above all thread-local destructors, which on Windows hang off the
//! image's TLS callbacks. tests/ runs it in every Windows build.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

pub const HEAP: u32 = 1 << 0;
pub const THREADS: u32 = 1 << 1;
pub const LOCKS: u32 = 1 << 2;
pub const THREAD_LOCAL_DESTRUCTORS: u32 = 1 << 3;
pub const ALL: u32 = HEAP | THREADS | LOCKS | THREAD_LOCAL_DESTRUCTORS;

static DROPPED: AtomicU32 = AtomicU32::new(0);

struct CountsDrop;

impl Drop for CountsDrop {
    fn drop(&mut self) {
        DROPPED.fetch_add(1, Ordering::SeqCst);
    }
}

thread_local! {
    static LOCAL: RefCell<Option<CountsDrop>> = const { RefCell::new(None) };
}

/// The bits of [`ALL`] that work.
pub fn run() -> u32 {
    const THREADS_RUN: u32 = 8;
    let mut passed = 0;

    let text: String = (0..1000).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
    if text.len() == 1000 && format!("{}{}", &text[..2], 7) == "ab7" {
        passed |= HEAP;
    }

    let before = DROPPED.load(Ordering::SeqCst);
    let state = Arc::new((Mutex::new(0u32), Condvar::new()));
    let handles: Vec<_> = (0..THREADS_RUN)
        .map(|_| {
            let state = Arc::clone(&state);
            thread::Builder::new().spawn(move || {
                LOCAL.with(|local| *local.borrow_mut() = Some(CountsDrop));
                let (count, changed) = &*state;
                if let Ok(mut count) = count.lock() {
                    *count += 1;
                    changed.notify_all();
                }
            })
        })
        .collect();
    let spawned = handles.iter().all(Result::is_ok);
    {
        let (count, changed) = &*state;
        let reached =
            count.lock().ok().and_then(|count| changed.wait_while(count, |count| spawned && *count < THREADS_RUN).ok());
        if reached.is_some_and(|count| *count == THREADS_RUN) {
            passed |= LOCKS;
        }
    }
    let joined = handles.into_iter().all(|handle| handle.is_ok_and(|handle| handle.join().is_ok()));
    if spawned && joined {
        passed |= THREADS;
    }
    // a joined thread has run its thread-local destructors
    if joined && DROPPED.load(Ordering::SeqCst) - before == THREADS_RUN {
        passed |= THREAD_LOCAL_DESTRUCTORS;
    }
    passed
}

/// The bits that work, of `MULLION_RS_SELFTEST_ALL` (15).
#[unsafe(no_mangle)]
pub extern "C" fn mullion_rs_selftest() -> u32 {
    run()
}

#[cfg(test)]
mod tests {
    #[test]
    fn passes_on_the_host() {
        assert_eq!(super::run(), super::ALL);
    }
}
