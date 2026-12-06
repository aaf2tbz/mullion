//! Upkeep of Metal's own cache folders, which hold the pipelines Metal compiled. Each program keeps one
//! (`mullion/<exe>/com.apple.metal`), and Metal never trims them.
//!
//! Every process holds its folder's `mullion.lock` shared for as long as it lives, so a process that can take the
//! lock alone knows no other is using the folder. The lock file's modification time records the last launch.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::log;

const LOCK_NAME: &str = "mullion.lock";
/// The folders are sized at most this often: sizing walks thousands of files, at a game's start.
const LIMIT_INTERVAL: Duration = Duration::from_secs(24 * 3600);
/// `MULLION_METAL_CACHE_LIMIT`'s default, in MB.
const DEFAULT_LIMIT_MB: u64 = 8192;
/// Metal's record of which binary archives' entries a program used (LMDB), in its cache folder.
const USAGE_NAME: &str = "archiveUsage.db";
/// The record is removed past this size. Metal gives it a map of 1 MB and never trims it: once full, every write to
/// it fails (`MDB_MAP_FULL`, logged at each) for all the program's later runs. A long session adds some 70 KB.
const USAGE_LIMIT: u64 = 768 << 10;

fn open_lock(folder: &Path) -> io::Result<File> {
    // std opens with O_CLOEXEC: a process this one starts (Wine's explorer) does not keep the lock
    OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o666).open(folder.join(LOCK_NAME))
}

fn flock(file: &File, operation: libc::c_int) -> io::Result<()> {
    loop {
        // SAFETY: the descriptor is the open file's
        if unsafe { libc::flock(file.as_raw_fd(), operation) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn touch(path: &Path) {
    if let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) {
        // SAFETY: a NUL-terminated path, and no times: now
        unsafe { libc::utimes(path.as_ptr(), std::ptr::null()) };
    }
}

fn background(name: &str, class: libc::qos_class_t, work: impl FnOnce() + Send + 'static) {
    let spawned = thread::Builder::new().name(name.into()).spawn(move || {
        // SAFETY: sets this thread's own class
        unsafe { libc::pthread_set_qos_class_self_np(class, 0) };
        work();
    });
    if let Err(error) = spawned {
        log("mullion", format_args!("Failed to start {name}: {error}"));
    }
}

/// Metal's working folders (`gpuarchiver-` and six digits, one per binary archive added to) that ended processes left
/// in `cache`. Takes the folder's lock shared for the rest of the process's life, and returns the folders to remove:
/// found only when the lock could be taken alone first, so all of them are of processes that ended.
///
/// With the lock taken alone, Metal's usage record is removed too once it nears the size at which Metal can write to
/// it no more ([`USAGE_LIMIT`]): here and not off this thread, before Metal opens it. Metal starts another.
pub fn take_lock_and_find_ended(cache: &Path) -> Vec<PathBuf> {
    let Ok(lock) = open_lock(cache) else { return Vec::new() };
    let mut ended = Vec::new();
    if flock(&lock, libc::LOCK_EX | libc::LOCK_NB).is_ok() {
        if let Ok(entries) = fs::read_dir(cache) {
            ended.extend(
                entries.flatten().filter(|e| e.file_name().as_bytes().starts_with(b"gpuarchiver-")).map(|e| e.path()),
            );
        }
        let usage = cache.join(USAGE_NAME);
        let bytes = fs::metadata(usage.join("data.mdb")).map_or(0, |meta| meta.len());
        if bytes >= USAGE_LIMIT && fs::remove_dir_all(&usage).is_ok() {
            log(
                "mullion",
                format_args!(
                    "Metal's record of archive use was nearly full ({} KB): removed {}",
                    bytes >> 10,
                    usage.display()
                ),
            );
        }
    }
    let _ = flock(&lock, libc::LOCK_SH);
    // held until the process ends
    std::mem::forget(lock);
    ended
}

/// The bytes a folder takes on disk.
pub fn folder_bytes(folder: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(folder) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => folder_bytes(&entry.path()),
            Ok(meta) => meta.blocks() * 512,
            Err(_) => 0,
        })
        .sum()
}

/// Holds the Metal caches of all programs under `programs` (each `<program>/<metal>`) to `limit` bytes: past it, the
/// folders of the programs launched longest ago are emptied, but never one a running process holds (its lock) nor
/// `own`, this process's. Returns the folders emptied.
pub fn limit_folders(programs: &Path, metal: &OsStr, own: &Path, limit: u64) -> Vec<PathBuf> {
    struct Folder {
        path: PathBuf,
        launched: i64,
        bytes: u64,
    }
    let mut folders = Vec::new();
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(programs) else { return Vec::new() };
    for entry in entries.flatten() {
        let path = entry.path().join(metal);
        if !path.is_dir() {
            continue;
        }
        let bytes = folder_bytes(&path);
        total += bytes;
        if path == own {
            continue;
        }
        // a launch is recorded as the lock file's time
        let launched = fs::metadata(path.join(LOCK_NAME)).or_else(|_| fs::metadata(&path)).map_or(0, |m| m.mtime());
        folders.push(Folder { path, launched, bytes });
    }
    folders.sort_by_key(|folder| folder.launched);
    let mut emptied = Vec::new();
    for folder in folders {
        if total <= limit {
            break;
        }
        let Ok(lock) = open_lock(&folder.path) else { continue };
        // a program that starts meanwhile waits for its folder to be emptied (take_lock_and_find_ended), and keeps it
        if flock(&lock, libc::LOCK_EX | libc::LOCK_NB).is_ok() {
            if let Ok(entries) = fs::read_dir(&folder.path) {
                for entry in entries.flatten().filter(|e| e.file_name() != LOCK_NAME) {
                    let path = entry.path();
                    let _ = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
                }
            }
            log(
                "mullion",
                format_args!(
                    "the Metal caches past {} MB: emptied {} ({} MB)",
                    limit >> 20,
                    folder.path.display(),
                    folder.bytes >> 20
                ),
            );
            total = total.saturating_sub(folder.bytes);
            emptied.push(folder.path);
        }
    }
    emptied
}

/// Whether the folders are due to be sized: at most once per [`LIMIT_INTERVAL`], kept as the time of
/// `<programs>/.limited`, which this stamps.
fn limit_due(programs: &Path) -> bool {
    let stamp = programs.join(".limited");
    let recent = fs::metadata(&stamp)
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| SystemTime::now().duration_since(at).is_ok_and(|age| age < LIMIT_INTERVAL));
    if recent {
        return false;
    }
    let _ = OpenOptions::new().write(true).create(true).truncate(false).mode(0o666).open(&stamp);
    touch(&stamp);
    true
}

/// What a process does of its Metal cache folder once Metal uses it: takes its lock, removes the working folders of
/// ended processes, records the launch, and, at most once a day, holds all programs' folders to
/// `MULLION_METAL_CACHE_LIMIT` MB (default 8192; 0: no limit). The removing and sizing run off this thread.
pub fn upkeep(cache: &Path) {
    let ended = take_lock_and_find_ended(cache);
    if !ended.is_empty() {
        background("mullion.metal-cache.archives", libc::qos_class_t::QOS_CLASS_UTILITY, move || {
            for folder in ended {
                let _ = fs::remove_dir_all(folder);
            }
        });
    }

    let megabytes = std::env::var("MULLION_METAL_CACHE_LIMIT")
        .ok()
        .filter(|given| !given.is_empty())
        .map_or(DEFAULT_LIMIT_MB, |given| leading_number(&given));
    let limit = megabytes.saturating_mul(1 << 20);
    touch(&cache.join(LOCK_NAME));
    if limit == 0 {
        return;
    }
    // the folders dxgi names: mullion/<program>/<metal>
    let (Some(programs), Some(metal)) = (cache.parent().and_then(Path::parent), cache.file_name()) else { return };
    if programs.file_name() != Some(OsStr::new("mullion")) || !limit_due(programs) {
        return;
    }
    let (programs, metal, own) = (programs.to_owned(), metal.to_owned(), cache.to_owned());
    background("mullion.metal-cache.limit", libc::qos_class_t::QOS_CLASS_BACKGROUND, move || {
        limit_folders(&programs, &metal, &own, limit);
    });
}

/// As strtoull: the leading digits, 0 without any.
fn leading_number(text: &str) -> u64 {
    text.trim_start()
        .bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0u64, |n, d| n.saturating_mul(10).saturating_add(u64::from(d - b'0')))
}

/// # Safety
/// `cache` is a NUL-terminated absolute path of a folder that exists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_metal_cache_upkeep(cache: *const std::ffi::c_char) {
    if cache.is_null() {
        return;
    }
    // SAFETY: the caller's
    let bytes = unsafe { std::ffi::CStr::from_ptr(cache) }.to_bytes();
    upkeep(Path::new(OsStr::from_bytes(bytes)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(programs: &Path, name: &str, bytes: usize, launched_days_ago: u64) -> PathBuf {
        let folder = programs.join(name).join("com.apple.metal");
        fs::create_dir_all(folder.join("nested")).unwrap();
        fs::write(folder.join("nested/functions.data"), vec![1u8; bytes]).unwrap();
        let lock = File::create(folder.join(LOCK_NAME)).unwrap();
        lock.set_modified(SystemTime::now() - Duration::from_secs(launched_days_ago * 86400)).unwrap();
        folder
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> =
            fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn oldest_launched_are_emptied_first_until_under_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let programs = dir.path().join("mullion");
        let mb = 1 << 20;
        let own = program(&programs, "own.exe", 4 * mb, 30);
        let old = program(&programs, "old.exe", 4 * mb, 20);
        let older = program(&programs, "older.exe", 4 * mb, 40);
        let recent = program(&programs, "recent.exe", 4 * mb, 1);
        fs::create_dir_all(programs.join("not-a-program")).unwrap();

        // 16 MB held to 9: the two launched longest ago go, but not this process's own, the oldest but one
        let emptied = limit_folders(&programs, OsStr::new("com.apple.metal"), &own, 9 * mb as u64);
        assert_eq!(emptied, [older.clone(), old.clone()]);
        assert_eq!(names(&older), [LOCK_NAME]);
        assert_eq!(names(&old), [LOCK_NAME]);
        assert_eq!(names(&recent), [LOCK_NAME, "nested"]);
        assert_eq!(names(&own), [LOCK_NAME, "nested"]);
    }

    #[test]
    fn a_folder_a_process_holds_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let programs = dir.path().join("mullion");
        let mb = 1 << 20;
        let own = program(&programs, "own.exe", mb, 1);
        let held = program(&programs, "held.exe", 4 * mb, 40);
        let free = program(&programs, "free.exe", 4 * mb, 20);
        // as a running process holds its folder
        let holder = open_lock(&held).unwrap();
        flock(&holder, libc::LOCK_SH).unwrap();

        let emptied = limit_folders(&programs, OsStr::new("com.apple.metal"), &own, mb as u64);
        assert_eq!(emptied, std::slice::from_ref(&free));
        assert_eq!(names(&held), [LOCK_NAME, "nested"]);
    }

    #[test]
    fn under_the_limit_nothing_goes() {
        let dir = tempfile::tempdir().unwrap();
        let programs = dir.path().join("mullion");
        let own = program(&programs, "own.exe", 1 << 20, 1);
        let other = program(&programs, "other.exe", 1 << 20, 40);
        assert!(limit_folders(&programs, OsStr::new("com.apple.metal"), &own, 64 << 20).is_empty());
        assert_eq!(names(&other), [LOCK_NAME, "nested"]);
    }

    #[test]
    fn archive_folders_are_found_only_when_no_process_holds_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path();
        fs::create_dir(cache.join("gpuarchiver-123456")).unwrap();
        fs::create_dir(cache.join("functions")).unwrap();

        let holder = open_lock(cache).unwrap();
        flock(&holder, libc::LOCK_SH).unwrap();
        assert!(take_lock_and_find_ended(cache).is_empty());
        drop(holder);
        // that call's own shared lock is held for the process's life, as a second process's would be: a lock of
        // this process's on another descriptor still excludes it, so the folder stays held
        assert!(take_lock_and_find_ended(cache).is_empty());

        let free = tempfile::tempdir().unwrap();
        fs::create_dir(free.path().join("gpuarchiver-000001")).unwrap();
        fs::create_dir(free.path().join("functions")).unwrap();
        assert_eq!(take_lock_and_find_ended(free.path()), [free.path().join("gpuarchiver-000001")]);
    }

    #[test]
    fn a_usage_record_near_its_limit_is_removed_when_no_process_holds_the_cache() {
        let record = |cache: &Path, bytes: u64| {
            fs::create_dir(cache.join(USAGE_NAME)).unwrap();
            File::create(cache.join(USAGE_NAME).join("data.mdb")).unwrap().set_len(bytes).unwrap();
            fs::write(cache.join(USAGE_NAME).join("lock.mdb"), b"").unwrap();
        };
        let small = tempfile::tempdir().unwrap();
        record(small.path(), USAGE_LIMIT - 1);
        take_lock_and_find_ended(small.path());
        assert_eq!(names(small.path()), [USAGE_NAME, LOCK_NAME]);

        let held = tempfile::tempdir().unwrap();
        record(held.path(), USAGE_LIMIT);
        let holder = open_lock(held.path()).unwrap();
        flock(&holder, libc::LOCK_SH).unwrap();
        take_lock_and_find_ended(held.path());
        assert_eq!(names(held.path()), [USAGE_NAME, LOCK_NAME]);

        let full = tempfile::tempdir().unwrap();
        record(full.path(), USAGE_LIMIT);
        fs::create_dir(full.path().join("functions")).unwrap();
        take_lock_and_find_ended(full.path());
        assert_eq!(names(full.path()), ["functions", LOCK_NAME]);
    }

    #[test]
    fn sized_once_a_day() {
        let dir = tempfile::tempdir().unwrap();
        assert!(limit_due(dir.path()));
        assert!(!limit_due(dir.path()));
        let stamp = File::options().write(true).open(dir.path().join(".limited")).unwrap();
        stamp.set_modified(SystemTime::now() - Duration::from_secs(25 * 3600)).unwrap();
        assert!(limit_due(dir.path()));
    }

    #[test]
    fn limits_parse_as_strtoull() {
        assert_eq!(leading_number("8192"), 8192);
        assert_eq!(leading_number("12abc"), 12);
        assert_eq!(leading_number("abc"), 0);
        assert_eq!(leading_number("0"), 0);
    }
}
