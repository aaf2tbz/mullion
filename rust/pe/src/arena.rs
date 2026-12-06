//! Which blocks of a piece of address space are handed out: the bookkeeping of Direct3D 12's `RecordingArena`
//! (src/d3d12/d3d12_recording_arena.hpp), which keeps the address space itself. A run is whole blocks in one piece,
//! the first that fit; it is given back whole. Blocks past a limit are not handed out until the limit is raised.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::log::{Level, log};

#[derive(Debug)]
pub struct Arena {
    /// a bit for each block, set while it is handed out
    used: Vec<u64>,
    blocks: usize,
    limit: usize,
    /// each run handed out: its first block, and how many
    runs: BTreeMap<usize, usize>,
}

impl Arena {
    /// `blocks` blocks, the first `usable` of them handed out (one at least)
    pub fn new(blocks: usize, usable: usize) -> Self {
        Self { used: vec![0; blocks.div_ceil(64)], blocks, limit: usable.max(1).min(blocks), runs: BTreeMap::new() }
    }

    /// how many blocks from the start are handed out
    pub fn usable(&self) -> usize {
        self.limit
    }

    /// hands out the first `usable` blocks, no fewer than it did
    pub fn grow(&mut self, usable: usize) {
        self.limit = usable.clamp(self.limit, self.blocks);
    }

    fn is_used(&self, block: usize) -> bool {
        self.used[block / 64] >> (block % 64) & 1 != 0
    }

    fn set(&mut self, first: usize, count: usize, used: bool) {
        for block in first..first + count {
            if used {
                self.used[block / 64] |= 1 << (block % 64);
            } else {
                self.used[block / 64] &= !(1 << (block % 64));
            }
        }
    }

    /// The first `count` free blocks in one piece, of those handed out: the first of them.
    pub fn acquire(&mut self, count: usize) -> Option<usize> {
        let count = count.max(1);
        let mut free = 0;
        let mut block = 0;
        while block < self.limit {
            // 64 used blocks at once
            if block % 64 == 0 && self.used[block / 64] == u64::MAX {
                free = 0;
                block += 64;
                continue;
            }
            free = if self.is_used(block) { 0 } else { free + 1 };
            block += 1;
            if free == count {
                let first = block - count;
                self.set(first, count, true);
                self.runs.insert(first, count);
                return Some(first);
            }
        }
        None
    }

    /// Gives back a run `acquire` gave: false, and nothing changes, for anything else.
    pub fn release(&mut self, first: usize, count: usize) -> bool {
        if self.runs.get(&first) != Some(&count) {
            return false;
        }
        self.runs.remove(&first);
        self.set(first, count, false);
        true
    }
}

/// An arena behind a lock, as C holds it.
pub struct Shared(Mutex<Arena>);

impl Shared {
    fn arena(&self) -> std::sync::MutexGuard<'_, Arena> {
        // a panic aborts, so a lock is never left poisoned by one
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// An arena of `blocks` blocks, the first `usable` handed out. Freed by `mullion_arena_free`.
#[unsafe(no_mangle)]
pub extern "C" fn mullion_arena_new(blocks: usize, usable: usize) -> *mut Shared {
    Box::into_raw(Box::new(Shared(Mutex::new(Arena::new(blocks, usable)))))
}

/// # Safety
/// `arena` is one `mullion_arena_new` gave and is not used again, or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_arena_free(arena: *mut Shared) {
    if !arena.is_null() {
        // SAFETY: the caller's
        drop(unsafe { Box::from_raw(arena) });
    }
}

/// # Safety
/// `arena` is one `mullion_arena_new` gave, as for every function below.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_arena_usable(arena: *const Shared) -> usize {
    // SAFETY: the caller's
    unsafe { &*arena }.arena().usable()
}

/// # Safety
/// See `mullion_arena_usable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_arena_grow(arena: *const Shared, usable: usize) {
    // SAFETY: the caller's
    unsafe { &*arena }.arena().grow(usable)
}

/// 1 and the run's first block in `first`, or 0 when no `count` blocks in one piece are free.
///
/// # Safety
/// See `mullion_arena_usable`; `first` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_arena_acquire(arena: *const Shared, count: usize, first: *mut usize) -> i32 {
    // SAFETY: the caller's
    match unsafe { &*arena }.arena().acquire(count) {
        Some(block) => {
            // SAFETY: the caller's
            unsafe { *first = block };
            1
        }
        None => 0,
    }
}

/// 1 when the run was one this arena gave and is given back; 0, and nothing changes, when it was not.
///
/// # Safety
/// See `mullion_arena_usable`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_arena_release(arena: *const Shared, first: usize, count: usize) -> i32 {
    // SAFETY: the caller's
    let released = unsafe { &*arena }.arena().release(first, count);
    if !released {
        log(Level::Error, format_args!("a recording arena was given back a run it did not give: {first}+{count}"));
    }
    released as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the C++ this replaced: first fit over a bit for each block
    struct Model {
        used: Vec<bool>,
        limit: usize,
    }

    impl Model {
        fn acquire(&mut self, count: usize) -> Option<usize> {
            let count = count.max(1);
            let mut free = 0;
            for block in 0..self.limit {
                free = if self.used[block] { 0 } else { free + 1 };
                if free == count {
                    let first = block + 1 - count;
                    self.used[first..=block].fill(true);
                    return Some(first);
                }
            }
            None
        }
    }

    fn random(state: &mut u64) -> usize {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state as usize
    }

    #[test]
    fn hands_out_the_first_blocks_that_fit() {
        let mut arena = Arena::new(200, 200);
        assert_eq!(arena.acquire(3), Some(0));
        assert_eq!(arena.acquire(70), Some(3));
        assert_eq!(arena.acquire(0), Some(73));
        assert!(arena.release(3, 70));
        assert_eq!(arena.acquire(71), Some(74));
        assert_eq!(arena.acquire(70), Some(3));
        assert_eq!(arena.acquire(56), None);
        assert_eq!(arena.acquire(55), Some(145));
    }

    #[test]
    fn hands_out_only_under_its_limit() {
        let mut arena = Arena::new(128, 0);
        assert_eq!(arena.usable(), 1);
        assert_eq!(arena.acquire(1), Some(0));
        assert_eq!(arena.acquire(1), None);
        arena.grow(66);
        assert_eq!(arena.acquire(66), None);
        assert_eq!(arena.acquire(65), Some(1));
        // never fewer, never more than it has
        arena.grow(2);
        assert_eq!(arena.usable(), 66);
        arena.grow(usize::MAX);
        assert_eq!(arena.usable(), 128);
        assert_eq!(arena.acquire(usize::MAX), None);
    }

    #[test]
    fn takes_back_only_a_run_it_gave() {
        let mut arena = Arena::new(64, 64);
        assert_eq!(arena.acquire(4), Some(0));
        assert_eq!(arena.acquire(4), Some(4));
        for (first, count) in [(0, 3), (0, 5), (1, 3), (8, 4), (0, 8), (1000, 1), (usize::MAX, usize::MAX)] {
            assert!(!arena.release(first, count));
        }
        assert_eq!(arena.acquire(60), None);
        assert!(arena.release(0, 4));
        assert!(!arena.release(0, 4));
        assert_eq!(arena.acquire(4), Some(0));
    }

    #[test]
    fn runs_never_overlap_and_are_where_the_first_fit_is() {
        let mut state = 0x9e3779b97f4a7c15;
        for round in 0..200 {
            let blocks = 1 + random(&mut state) % 700;
            let limit = random(&mut state) % (blocks + 1);
            let mut arena = Arena::new(blocks, limit);
            let mut model = Model { used: vec![false; blocks], limit: limit.max(1).min(blocks) };
            let mut held: Vec<(usize, usize)> = Vec::new();
            for _ in 0..2000 {
                match random(&mut state) % 8 {
                    0..4 => {
                        let count = random(&mut state) % if round % 2 == 0 { 9 } else { 90 };
                        let run = arena.acquire(count);
                        assert_eq!(run, model.acquire(count));
                        if let Some(first) = run {
                            let count = count.max(1);
                            assert!(first + count <= arena.usable());
                            assert!(
                                held.iter().all(|&(other, length)| first + count <= other || other + length <= first)
                            );
                            held.push((first, count));
                        }
                    }
                    4..7 if !held.is_empty() => {
                        let (first, count) = held.swap_remove(random(&mut state) % held.len());
                        assert!(arena.release(first, count));
                        model.used[first..first + count].fill(false);
                    }
                    _ => {
                        let usable = random(&mut state) % (blocks + 8);
                        arena.grow(usable);
                        model.limit = usable.clamp(model.limit, blocks);
                        assert_eq!(arena.usable(), model.limit);
                    }
                }
            }
            // everything given back leaves it empty
            for (first, count) in held {
                assert!(arena.release(first, count));
            }
            assert!(arena.used.iter().all(|&word| word == 0) && arena.runs.is_empty());
        }
    }

    #[test]
    fn threads_share_one_through_its_c_functions() {
        let arena = mullion_arena_new(4096, 4096) as usize;
        let threads: Vec<_> = (0..8)
            .map(|thread| {
                std::thread::spawn(move || {
                    let arena = arena as *const Shared;
                    let mut state = 0x1234_5678_9abc_def1 + thread as u64;
                    for _ in 0..2000 {
                        let count = 1 + random(&mut state) % 16;
                        let mut first = 0;
                        // SAFETY: the arena lives until the threads are joined
                        unsafe {
                            assert_eq!(mullion_arena_acquire(arena, count, &mut first), 1);
                            assert_eq!(mullion_arena_release(arena, first, count), 1);
                        }
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        // SAFETY: made above, and no thread has it now
        unsafe {
            assert_eq!(mullion_arena_usable(arena as *const Shared), 4096);
            let mut first = 1;
            assert_eq!(mullion_arena_acquire(arena as *const Shared, 4096, &mut first), 1);
            assert_eq!(first, 0);
            mullion_arena_free(arena as *mut Shared);
        }
    }
}
