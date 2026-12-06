//! Mullion's store of converted shaders: one SQLite file per converter version, read by many threads at once and
//! written by one background thread. cache.c's CacheReader and CacheWriter (the objects the Windows side holds) call
//! these through include/mullion_shader_cache.h.
//!
//! - A reader keeps up to [`READER_CONNECTIONS`] read-only connections between lookups. A lookup takes one or opens
//!   another, so lookups on different threads never wait for each other.
//! - Every writer's writes go through one thread, in the order they were asked for, so the thread that converted a
//!   shader does not wait for the store. A process that exits in order writes what is still queued (an `atexit`
//!   handler); one that is killed loses it and converts it again.
//! - Writers of different processes (two games, or MetalSharp's FEX and x86_64 builds sharing a cache) take an
//!   exclusive `flock` on `<store>-lock` around each write and around creating the table.

use std::collections::VecDeque;
use std::ffi::{CStr, c_char};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::thread::JoinHandleExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;

use rusqlite::{Connection, OpenFlags, OptionalExtension};

pub mod metal_cache;

/// how long a connection waits for another's lock on the store, where SQLite would otherwise fail at once and
/// rusqlite wait 5 s
const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(100);

/// How many connections a reader keeps open between lookups. Lookups of more threads than that at once open and close
/// a connection around themselves.
pub const READER_CONNECTIONS: usize = 8;

/// The file one converter version stores in, beside the name asked for: `shaders.db` at version 7 is `shaders.v7.db`.
pub fn versioned(path: &Path, version: u64) -> PathBuf {
    let stem = path.with_extension("");
    let mut name = stem.into_os_string();
    name.push(format!(".v{version}"));
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    PathBuf::from(name)
}

/// The version a store's file name gives right after `stem` (`130` for `shaders_400.v130.db` after `shaders_400.`), or
/// 0 for a store from before versions, named as the stem itself.
pub fn name_version(name: &[u8], stem: &[u8]) -> u64 {
    let Some(rest) = name.strip_prefix(stem) else { return 0 };
    let Some(digits) = rest.strip_prefix(b"v") else { return 0 };
    // as strtoull: the leading digits, saturating
    digits
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .fold(0u64, |n, d| n.saturating_mul(10).saturating_add(u64::from(d - b'0')))
}

/// Removes the stores of older versions beside `stem`. No version reads what another stored, so a store that kept them
/// all would grow by a whole version's conversions at every new one.
///
/// `stem` is the path up to the version (`…/shaders_400.`), `kept` the store in use. Files whose names start as the
/// stem's and not as `kept`'s go if their version is older; a newer version's stay, because two Mullions can share a
/// game's cache and the older one would otherwise remove the newer one's at every switch. A process that still has a
/// removed store open keeps it until it ends.
pub fn remove_other_versions(stem: &Path, kept: &Path) {
    let (Some(directory), Some(stem_name), Some(kept_name)) = (stem.parent(), stem.file_name(), kept.file_name())
    else {
        return;
    };
    let stem_name = stem_name.as_bytes();
    let kept_name = kept_name.as_bytes();
    let version = name_version(kept_name, stem_name);
    let Ok(entries) = std::fs::read_dir(directory) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.as_bytes();
        if name.starts_with(stem_name) && !name.starts_with(kept_name) && name_version(name, stem_name) < version {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn log(owner: &str, message: std::fmt::Arguments) {
    // not eprintln!, which panics (an abort, under C callers) when stderr cannot be written
    use std::io::Write;
    let _ = writeln!(io::stderr(), "[{owner}] {message}");
}

/// An exclusive `flock`, released when dropped.
struct FileLock<'a>(&'a File);

impl<'a> FileLock<'a> {
    fn exclusive(file: &'a File) -> io::Result<Self> {
        loop {
            // SAFETY: the descriptor is the open file's for as long as the borrow lives
            if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0 {
                return Ok(FileLock(file));
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
}

impl Drop for FileLock<'_> {
    fn drop(&mut self) {
        // SAFETY: as in exclusive
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Reader

pub struct Reader {
    path: PathBuf,
    select: String,
    idle: Mutex<Vec<Connection>>,
}

impl Reader {
    /// Opens the store of `version` beside `path` (an absolute path whose folder exists). The first connection tells
    /// whether the store can be read at all: without its table there is nothing to read.
    pub fn open(path: &Path, version: u64) -> Option<Reader> {
        let reader = Reader {
            path: versioned(path, version),
            select: format!("SELECT value FROM cache_{version} WHERE key = ?1"),
            idle: Mutex::new(Vec::with_capacity(READER_CONNECTIONS)),
        };
        let first = reader.connect()?;
        reader.idle.lock().ok()?.push(first);
        Some(reader)
    }

    fn connect(&self) -> Option<Connection> {
        // NO_MUTEX: a connection is used by one thread at a time, which the pool guarantees
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = match Connection::open_with_flags(&self.path, flags) {
            Ok(connection) => connection,
            Err(error) => {
                log("CacheReader", format_args!("Failed to open DB: {error}"));
                return None;
            }
        };
        // a lookup waits this long for the store's lock before it counts as a miss
        let _ = connection.busy_timeout(BUSY_TIMEOUT);
        if let Err(error) = connection.prepare_cached(&self.select) {
            log("CacheReader", format_args!("Failed to prepare SELECT: {error}"));
            return None;
        }
        Some(connection)
    }

    /// The value stored for `key`, copied out of SQLite.
    pub fn get(&self, key: &[u8]) -> Option<Box<[u8]>> {
        let taken = self.idle.lock().ok().and_then(|mut idle| idle.pop());
        let connection = match taken {
            Some(connection) => connection,
            None => self.connect()?,
        };
        let found = connection.prepare_cached(&self.select).and_then(|mut statement| {
            // the statement is reset when it goes back to the cache, which ends the read: the next lookup on the
            // connection sees what was written since
            statement.query_row([key], |row| row.get_ref(0).map(|value| value.as_blob().map(Box::from))).optional()
        });
        let value = match found {
            Ok(Some(Ok(bytes))) => Some(bytes),
            Ok(Some(Err(error))) => {
                log("CacheReader", format_args!("Lookup read a value that is not a blob: {error}"));
                None
            }
            Ok(None) => None,
            Err(error) => {
                log("CacheReader", format_args!("Lookup failed: {error}"));
                None
            }
        };
        if let Ok(mut idle) = self.idle.lock()
            && idle.len() < READER_CONNECTIONS
        {
            idle.push(connection);
        }
        value
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Writer

pub struct Writer {
    // the write thread's alone; the mutex makes the writer shareable with it
    connection: Mutex<Connection>,
    insert: String,
    delete: String,
    lock: File,
}

impl Writer {
    /// Opens (creating it if needed) the store of `version` beside `path`, an absolute path whose folder exists, and
    /// removes those of older versions.
    pub fn open(path: &Path, version: u64) -> Option<Writer> {
        // the unversioned name's own file among them: a store from before versions had no version in its name
        let mut stem = path.with_extension("").into_os_string();
        stem.push(".");
        let store = versioned(path, version);
        remove_other_versions(Path::new(&stem), &store);

        let mut lock_path = store.clone().into_os_string();
        lock_path.push("-lock");
        let lock =
            match OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o666).open(&lock_path) {
                Ok(lock) => lock,
                Err(error) => {
                    log(
                        "CacheWriter",
                        format_args!("Failed to open file for locking {}: {error}", Path::new(&lock_path).display()),
                    );
                    return None;
                }
            };

        let table = format!("cache_{version}");
        let connection = {
            let _held = match FileLock::exclusive(&lock) {
                Ok(held) => held,
                Err(error) => {
                    log("CacheWriter", format_args!("Failed to lock DB: {error}"));
                    return None;
                }
            };
            let flags =
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let connection = match Connection::open_with_flags(&store, flags) {
                Ok(connection) => connection,
                Err(error) => {
                    log("CacheWriter", format_args!("Failed to open DB: {error}"));
                    return None;
                }
            };
            let _ = connection.busy_timeout(BUSY_TIMEOUT);
            // readers read while it writes: without WAL they would wait for or fail on its writes
            match connection.query_row("PRAGMA journal_mode=WAL", [], |row| row.get::<_, String>(0)) {
                Ok(mode) if mode.eq_ignore_ascii_case("wal") => {}
                Ok(mode) => {
                    log("CacheWriter", format_args!("Failed to enable WAL: {mode}"));
                    return None;
                }
                Err(error) => {
                    log("CacheWriter", format_args!("Failed to enable WAL: {error}"));
                    return None;
                }
            }
            if let Err(error) = connection.execute_batch("PRAGMA synchronous=NORMAL;") {
                log("CacheWriter", format_args!("Failed to set synchronous=NORMAL: {error}"));
                return None;
            }
            if let Err(error) = connection.execute_batch(&format!(
                "CREATE TABLE IF NOT EXISTS {table} (key BLOB PRIMARY KEY, value BLOB NOT NULL);"
            )) {
                log("CacheWriter", format_args!("Failed to create table: {error}"));
            }
            connection
        };

        let writer = Writer {
            insert: format!("INSERT OR REPLACE INTO {table} (key, value) VALUES (?1, ?2)"),
            delete: format!("DELETE FROM {table} WHERE key = ?1"),
            connection: Mutex::new(connection),
            lock,
        };
        {
            let connection = writer.connection.lock().ok()?;
            if let Err(error) = connection.prepare_cached(&writer.insert).and(connection.prepare_cached(&writer.delete))
            {
                log("CacheWriter", format_args!("Failed to prepare write: {error}"));
                return None;
            }
        }
        Some(writer)
    }

    /// Stores `value` for `key`, or removes `key` without a value, now and on this thread.
    pub fn write(&self, key: &[u8], value: Option<&[u8]>) {
        let _held = match FileLock::exclusive(&self.lock) {
            Ok(held) => held,
            Err(error) => {
                log("CacheWriter", format_args!("Failed to lock DB: {error}"));
                return;
            }
        };
        let Ok(connection) = self.connection.lock() else { return };
        let result = match value {
            Some(value) => {
                connection.prepare_cached(&self.insert).and_then(|mut s| s.execute(rusqlite::params![key, value]))
            }
            None => connection.prepare_cached(&self.delete).and_then(|mut s| s.execute([key])),
        };
        if let Err(error) = result {
            log("CacheWriter", format_args!("Failed to write: {error}"));
        }
    }
}

struct Job {
    writer: Arc<Writer>,
    key: Box<[u8]>,
    value: Option<Box<[u8]>>,
}

// The queue every writer's writes go through. It is a mutex and two condition variables, not a channel: `flush` runs
// from `atexit`, after the exiting thread's thread-locals are gone, and std's channels and `thread::current` need
// them (pthread mutexes and condition variables do not)
struct Queue {
    jobs: VecDeque<Job>,
    queued: u64,
    done: u64,
    // the write thread's, to tell when it is the one asking to flush
    thread: Option<libc::pthread_t>,
}

struct WriteQueue {
    queue: Mutex<Queue>,
    work: Condvar,
    finished: Condvar,
}

static WRITES: WriteQueue = WriteQueue {
    queue: Mutex::new(Queue { jobs: VecDeque::new(), queued: 0, done: 0, thread: None }),
    work: Condvar::new(),
    finished: Condvar::new(),
};

static WRITE_THREAD: OnceLock<bool> = OnceLock::new();

extern "C" fn flush_at_exit() {
    flush();
}

fn write_loop() {
    // SAFETY: sets this thread's own class, as the dispatch queue it replaces ran at
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
    let Ok(mut queue) = WRITES.queue.lock() else { return };
    loop {
        let job = match queue.jobs.pop_front() {
            Some(job) => job,
            None => {
                queue = match WRITES.work.wait(queue) {
                    Ok(queue) => queue,
                    Err(_) => return,
                };
                continue;
            }
        };
        drop(queue);
        job.writer.write(&job.key, job.value.as_deref());
        drop(job);
        queue = match WRITES.queue.lock() {
            Ok(queue) => queue,
            Err(_) => return,
        };
        queue.done += 1;
        WRITES.finished.notify_all();
    }
}

/// Whether the write thread runs, starting it the first time.
fn write_thread() -> bool {
    *WRITE_THREAD.get_or_init(|| {
        match thread::Builder::new().name("mullion.shader-cache.writes".into()).spawn(write_loop) {
            Ok(handle) => {
                if let Ok(mut queue) = WRITES.queue.lock() {
                    queue.thread = Some(handle.as_pthread_t());
                }
                // SAFETY: registers a function that lives as long as the process
                unsafe { libc::atexit(flush_at_exit) };
                true
            }
            Err(error) => {
                log("CacheWriter", format_args!("Failed to start the write thread: {error}"));
                false
            }
        }
    })
}

/// Queues a write on the write thread, in the order asked for: the queue keeps the writer until it has run. Without
/// the thread (it could not start) the write is made now.
pub fn set(writer: &Arc<Writer>, key: &[u8], value: Option<&[u8]>) {
    if write_thread()
        && let Ok(mut queue) = WRITES.queue.lock()
    {
        queue.jobs.push_back(Job { writer: Arc::clone(writer), key: key.into(), value: value.map(Box::from) });
        queue.queued += 1;
        WRITES.work.notify_one();
        return;
    }
    writer.write(key, value);
}

/// Waits for every write queued so far.
pub fn flush() {
    let Ok(mut queue) = WRITES.queue.lock() else { return };
    // the write thread waiting for its own queue would never return
    // SAFETY: pthread_self has no preconditions
    if queue.thread.is_some_and(|thread| unsafe { libc::pthread_equal(thread, libc::pthread_self()) } != 0) {
        return;
    }
    let target = queue.queued;
    while queue.done < target {
        queue = match WRITES.finished.wait(queue) {
            Ok(queue) => queue,
            Err(_) => return,
        };
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// C interface (include/mullion_shader_cache.h)

/// # Safety
/// `ptr` is null or a NUL-terminated string.
unsafe fn path_arg<'a>(ptr: *const c_char) -> Option<&'a Path> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the caller's
    let bytes = unsafe { CStr::from_ptr(ptr) }.to_bytes();
    Some(Path::new(std::ffi::OsStr::from_bytes(bytes)))
}

/// # Safety
/// `ptr` is null only with `length` 0, else `length` readable bytes.
unsafe fn bytes_arg<'a>(ptr: *const u8, length: usize) -> &'a [u8] {
    if ptr.is_null() || length == 0 {
        &[]
    } else {
        // SAFETY: the caller's
        unsafe { std::slice::from_raw_parts(ptr, length) }
    }
}

/// # Safety
/// `path` is a NUL-terminated absolute path whose folder exists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_cache_reader_open(path: *const c_char, version: u64) -> *mut Reader {
    // SAFETY: the caller's
    match unsafe { path_arg(path) }.and_then(|path| Reader::open(path, version)) {
        Some(reader) => Box::into_raw(Box::new(reader)),
        None => std::ptr::null_mut(),
    }
}

/// Looks `key` up. On a hit, returns true and gives the value in `*value` and `*length`, to be freed with
/// `mullion_cache_free`.
///
/// # Safety
/// `reader` is from `mullion_cache_reader_open`; `key` has `key_length` bytes; `value` and `length` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_cache_reader_get(
    reader: *const Reader,
    key: *const u8,
    key_length: usize,
    value: *mut *mut u8,
    length: *mut usize,
) -> bool {
    // SAFETY: the caller's
    let (Some(reader), key) = (unsafe { reader.as_ref() }, unsafe { bytes_arg(key, key_length) }) else {
        return false;
    };
    match reader.get(key) {
        Some(bytes) => {
            let bytes = Box::into_raw(bytes);
            // SAFETY: the caller's
            unsafe {
                *length = bytes.len();
                *value = bytes.cast::<u8>();
            }
            true
        }
        None => false,
    }
}

/// # Safety
/// `value` and `length` are a value `mullion_cache_reader_get` gave, freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_cache_free(value: *mut u8, length: usize) {
    if !value.is_null() {
        // SAFETY: the caller's: the box mullion_cache_reader_get leaked
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(value, length)) });
    }
}

/// # Safety
/// `reader` is null or from `mullion_cache_reader_open`, closed once, with no lookup on it running.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_cache_reader_close(reader: *mut Reader) {
    if !reader.is_null() {
        // SAFETY: the caller's
        drop(unsafe { Box::from_raw(reader) });
    }
}

/// # Safety
/// `path` is a NUL-terminated absolute path whose folder exists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_cache_writer_open(path: *const c_char, version: u64) -> *const Writer {
    // SAFETY: the caller's
    match unsafe { path_arg(path) }.and_then(|path| Writer::open(path, version)) {
        Some(writer) => Arc::into_raw(Arc::new(writer)),
        None => std::ptr::null(),
    }
}

/// Queues storing `value` for `key` (or, with a null `value`, removing `key`). Both are copied.
///
/// # Safety
/// `writer` is from `mullion_cache_writer_open`; `key` has `key_length` bytes; `value` is null or has `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_cache_writer_set(
    writer: *const Writer,
    key: *const u8,
    key_length: usize,
    value: *const u8,
    length: usize,
) {
    if writer.is_null() {
        return;
    }
    // SAFETY: the caller's: a reference the caller holds, counted again for the queue
    let writer = unsafe {
        Arc::increment_strong_count(writer);
        Arc::from_raw(writer)
    };
    // SAFETY: the caller's
    let (key, value) = unsafe { (bytes_arg(key, key_length), (!value.is_null()).then(|| bytes_arg(value, length))) };
    set(&writer, key, value);
}

/// Drops the caller's reference: writes still queued keep the writer until they have run.
///
/// # Safety
/// `writer` is null or from `mullion_cache_writer_open`, closed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_cache_writer_close(writer: *const Writer) {
    if !writer.is_null() {
        // SAFETY: the caller's
        drop(unsafe { Arc::from_raw(writer) });
    }
}

/// Waits for every write queued so far.
#[unsafe(no_mangle)]
pub extern "C" fn mullion_cache_flush() {
    flush();
}

/// # Safety
/// Both are NUL-terminated paths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_cache_remove_other_versions(stem: *const c_char, kept: *const c_char) {
    // SAFETY: the caller's
    if let (Some(stem), Some(kept)) = unsafe { (path_arg(stem), path_arg(kept)) } {
        remove_other_versions(stem, kept);
    }
}

#[cfg(test)]
mod tests;
