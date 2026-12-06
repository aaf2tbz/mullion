//! The compile threads of the Windows side: Direct3D 12's pool of deferred pipelines ([`Pool`], [`Task`]) and
//! Direct3D 11's scheduler of tasks that wait on one another ([`Scheduler`]). What a task does, and what a thread's
//! priority is, are the C++ side's, given as functions; who runs what and when is here, and `tests` checks it under
//! every interleaving of its threads (loom: `RUSTFLAGS="--cfg loom" cargo test -p mullion-pe --release pool`).

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;

use crate::log::{Level, log};
use sync::{Arc, AtomicBool, AtomicU64, Condvar, Mutex, MutexGuard, Ordering};

#[cfg(not(loom))]
mod sync {
    pub use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    pub use std::sync::{Arc, Condvar, Mutex, MutexGuard};
    pub type JoinHandle = std::thread::JoinHandle<()>;

    /// A megabyte of stack, as Mullion's own threads have.
    pub fn spawn(name: &str, run: impl FnOnce() + Send + 'static) -> std::io::Result<JoinHandle> {
        std::thread::Builder::new().name(name.into()).stack_size(1 << 20).spawn(run)
    }
}

#[cfg(loom)]
mod sync {
    pub use loom::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    pub use loom::sync::{Arc, Condvar, Mutex, MutexGuard};
    pub type JoinHandle = loom::thread::JoinHandle<()>;

    pub fn spawn(_name: &str, run: impl FnOnce() + Send + 'static) -> std::io::Result<JoinHandle> {
        Ok(loom::thread::spawn(run))
    }
}

/// a panic aborts, so no lock is left poisoned by one
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn wait<'a, T>(condition: &Condvar, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
    condition.wait(guard).unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What a draw will wait for, and what nothing waits for: taken only when no normal task is queued, a few at a time.
pub const LANE_NORMAL: u32 = 0;
pub const LANE_BACKGROUND: u32 = 1;

/// Runs a task's work; `lane` is the lane a pool thread took it from, [`LANE_NORMAL`] on a thread that waited.
pub type RunFn = unsafe extern "C" fn(context: *mut c_void, lane: u32);
/// The work goes: after it ran, or without running. Once for each task.
pub type DropFn = unsafe extern "C" fn(context: *mut c_void);
/// At the start of each thread, for its priority.
pub type ThreadFn = unsafe extern "C" fn();

struct Work {
    run: RunFn,
    drop: DropFn,
    context: *mut c_void,
}

// SAFETY: the C++ side gives work that any thread may run and drop
unsafe impl Send for Work {}

impl Work {
    fn run(self, lane: u32) {
        // SAFETY: the functions and their context are the caller's of mullion_task_new, for one run and one drop
        unsafe {
            (self.run)(self.context, lane);
            (self.drop)(self.context);
        }
    }

    fn discard(self) {
        // SAFETY: as in run
        unsafe { (self.drop)(self.context) }
    }
}

enum State {
    /// not begun: whoever takes the work runs it
    Queued(Work),
    Running,
    Done,
}

/// Work done once: by a pool thread, or by the first thread that waits for it when none has begun it.
pub struct Task {
    state: Mutex<State>,
    done: Condvar,
}

impl Task {
    pub fn new(run: RunFn, drop: DropFn, context: *mut c_void) -> Arc<Self> {
        Arc::new(Self { state: Mutex::new(State::Queued(Work { run, drop, context })), done: Condvar::new() })
    }

    /// the work, if no one has taken it
    fn take(&self) -> Option<Work> {
        let mut state = lock(&self.state);
        match std::mem::replace(&mut *state, State::Running) {
            State::Queued(work) => Some(work),
            other => {
                *state = other;
                None
            }
        }
    }

    fn finish(&self) {
        *lock(&self.state) = State::Done;
        self.done.notify_all();
    }

    fn wait_done(&self) {
        let mut state = lock(&self.state);
        while !matches!(*state, State::Done) {
            state = wait(&self.done, state);
        }
    }

    /// A pool thread's turn: nothing when a waiter has taken it, or it was cancelled.
    fn run(&self, lane: u32) {
        if let Some(work) = self.take() {
            work.run(lane);
            self.finish();
        }
    }

    /// The work is done when this returns: done here when no thread has begun it.
    pub fn wait(&self) {
        match self.take() {
            Some(work) => {
                work.run(LANE_NORMAL);
                self.finish();
            }
            None => self.wait_done(),
        }
    }

    /// Work that has not begun is dropped without running (true); work under way is finished first.
    pub fn cancel(&self) -> bool {
        match self.take() {
            Some(work) => {
                work.discard();
                self.finish();
                true
            }
            None => {
                self.wait_done();
                false
            }
        }
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        // never queued, waited for or cancelled
        if let Some(work) = self.take() {
            work.discard();
        }
    }
}

#[derive(Default)]
struct Queues {
    normal: VecDeque<Arc<Task>>,
    background: VecDeque<Arc<Task>>,
    background_running: u32,
    closed: bool,
}

struct PoolShared {
    queues: Mutex<Queues>,
    queued: Condvar,
    background_threads: u32,
}

/// Threads that run queued tasks: the normal lane first, and of the background lane `background_threads` at a time.
pub struct Pool {
    shared: Arc<PoolShared>,
    threads: Mutex<Vec<sync::JoinHandle>>,
}

impl Pool {
    pub fn new(threads: u32, background_threads: u32, start: Option<ThreadFn>) -> Self {
        let shared = Arc::new(PoolShared {
            queues: Mutex::new(Queues::default()),
            queued: Condvar::new(),
            background_threads: background_threads.max(1),
        });
        let mut handles = Vec::new();
        for _ in 0..threads.max(1) {
            let shared = shared.clone();
            match sync::spawn("mullion-compile", move || shared.work(start)) {
                Ok(handle) => handles.push(handle),
                Err(error) => log(Level::Error, format_args!("no compile thread: {error}")),
            }
        }
        Self { shared, threads: Mutex::new(handles) }
    }

    pub fn submit(&self, task: Arc<Task>, lane: u32) {
        {
            let mut queues = lock(&self.shared.queues);
            if lane == LANE_BACKGROUND { &mut queues.background } else { &mut queues.normal }.push_back(task);
        }
        self.shared.queued.notify_one();
    }

    /// Its threads end once they have run what is queued. Direct3D 12's pool is never closed: a process may end with
    /// pipelines still queued.
    pub fn close(&self) {
        lock(&self.shared.queues).closed = true;
        self.shared.queued.notify_all();
        let handles = std::mem::take(&mut *lock(&self.threads));
        for handle in handles {
            let _ = handle.join();
        }
    }
}

impl PoolShared {
    fn work(&self, start: Option<ThreadFn>) {
        if let Some(start) = start {
            // SAFETY: the caller's of mullion_pool_new, for any thread
            unsafe { start() }
        }
        loop {
            let (task, lane) = {
                let mut queues = lock(&self.queues);
                loop {
                    // the application's first: a draw may wait for it
                    if let Some(task) = queues.normal.pop_front() {
                        break (task, LANE_NORMAL);
                    }
                    if queues.background_running < self.background_threads
                        && let Some(task) = queues.background.pop_front()
                    {
                        queues.background_running += 1;
                        break (task, LANE_BACKGROUND);
                    }
                    if queues.closed && queues.background.is_empty() {
                        return;
                    }
                    queues = wait(&self.queued, queues);
                }
            };
            task.run(lane);
            // what the work held goes before the next is taken
            drop(task);
            if lane == LANE_BACKGROUND {
                lock(&self.queues).background_running -= 1;
                // another background task may begin now, on any thread waiting
                self.queued.notify_all();
            }
        }
    }
}

/// A task of Direct3D 11's, as the C++ side knows it.
pub type Item = *mut c_void;

/// What the scheduler asks of the C++ side's tasks.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SchedulerFns {
    /// Runs the task: the task itself when it is done, or another it must wait for, after which it is run again.
    pub run: unsafe extern "C" fn(task: Item) -> Item,
    pub is_done: unsafe extern "C" fn(task: Item) -> i32,
    pub set_done: unsafe extern "C" fn(task: Item),
    pub thread_start: Option<ThreadFn>,
}

#[derive(Default)]
struct SchedulerQueues {
    tasks: VecDeque<usize>,
    /// tasks whose dependency is done: before new ones
    continuations: VecDeque<usize>,
    threads: Vec<sync::JoinHandle>,
    max_threads: usize,
    destroyed: bool,
}

struct SchedulerShared {
    functions: SchedulerFns,
    queues: Mutex<SchedulerQueues>,
    queued: Condvar,
    /// the tasks that wait for each task. A task is marked done under this lock, so none is added for one that is
    waiting: Mutex<HashMap<usize, Vec<usize>>>,
    running: AtomicU64,
    destroyed: AtomicBool,
}

// SAFETY: the tasks are the C++ side's, which any of its threads may run
unsafe impl Send for SchedulerShared {}
unsafe impl Sync for SchedulerShared {}

/// Threads that run tasks which may wait on one another; more threads are started, up to a limit, when every one is
/// busy as a task comes.
pub struct Scheduler {
    shared: Arc<SchedulerShared>,
}

impl Scheduler {
    pub fn new(functions: SchedulerFns, threads: u32, max_threads: u32) -> Self {
        let shared = Arc::new(SchedulerShared {
            functions,
            queues: Mutex::new(SchedulerQueues {
                max_threads: max_threads.max(threads) as usize,
                ..Default::default()
            }),
            queued: Condvar::new(),
            waiting: Mutex::new(HashMap::new()),
            running: AtomicU64::new(0),
            destroyed: AtomicBool::new(false),
        });
        {
            let mut queues = lock(&shared.queues);
            for _ in 0..threads {
                SchedulerShared::start_thread(&shared, &mut queues);
            }
        }
        Self { shared }
    }

    pub fn submit(&self, task: Item) {
        {
            let mut queues = lock(&self.shared.queues);
            queues.tasks.push_back(task as usize);
            let threads = queues.threads.len();
            if self.shared.running.load(Ordering::Relaxed) == threads as u64 && threads < queues.max_threads {
                SchedulerShared::start_thread(&self.shared, &mut queues);
            }
        }
        self.shared.queued.notify_one();
    }

    pub fn running_threads(&self) -> u64 {
        self.shared.running.load(Ordering::Relaxed)
    }
}

impl Drop for Scheduler {
    /// Its threads finish the task each is running and end; what is queued is left.
    fn drop(&mut self) {
        let threads = {
            let mut queues = lock(&self.shared.queues);
            queues.destroyed = true;
            self.shared.destroyed.store(true, Ordering::SeqCst);
            // a running task can submit another while the threads are joined
            queues.max_threads = 0;
            std::mem::take(&mut queues.threads)
        };
        self.shared.queued.notify_all();
        for thread in threads {
            let _ = thread.join();
        }
    }
}

impl SchedulerShared {
    fn start_thread(shared: &Arc<Self>, queues: &mut SchedulerQueues) {
        let own = shared.clone();
        match sync::spawn("mullion-d3d11-compile", move || own.work()) {
            Ok(handle) => queues.threads.push(handle),
            Err(error) => log(Level::Error, format_args!("no compile thread: {error}")),
        }
    }

    fn work(&self) {
        let functions = self.functions;
        if let Some(start) = functions.thread_start {
            // SAFETY: the caller's of mullion_scheduler_new, for any thread
            unsafe { start() }
        }
        while !self.destroyed.load(Ordering::SeqCst) {
            let task = {
                let mut queues = lock(&self.queues);
                loop {
                    if let Some(task) = queues.continuations.pop_front().or_else(|| queues.tasks.pop_front()) {
                        break task;
                    }
                    if queues.destroyed {
                        return;
                    }
                    queues = wait(&self.queued, queues);
                }
            };
            self.running.fetch_add(1, Ordering::Relaxed);
            loop {
                // SAFETY: a task the C++ side submitted, which is its until it is done
                let next = unsafe { (functions.run)(task as Item) } as usize;
                if next == task {
                    let resumed = {
                        let mut waiting = lock(&self.waiting);
                        let resumed = waiting.remove(&task).unwrap_or_default();
                        // SAFETY: as above
                        unsafe { (functions.set_done)(task as Item) };
                        resumed
                    };
                    lock(&self.queues).continuations.extend(resumed);
                    self.queued.notify_all();
                } else {
                    let mut waiting = lock(&self.waiting);
                    // SAFETY: a task this one names is the C++ side's too
                    if unsafe { (functions.is_done)(next as Item) } != 0 {
                        // done since the task asked for it
                        continue;
                    }
                    waiting.entry(next).or_default().push(task);
                }
                break;
            }
            self.running.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// A task of one reference, which `mullion_task_release` gives back. `drop` is called once: after `run`, or in its
/// place when the task is cancelled or released without having run.
#[unsafe(no_mangle)]
pub extern "C" fn mullion_task_new(run: RunFn, drop: DropFn, context: *mut c_void) -> *const Task {
    Arc::into_raw(Task::new(run, drop, context))
}

/// # Safety
/// `task` is a reference `mullion_task_new` gave, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_task_release(task: *const Task) {
    if !task.is_null() {
        // SAFETY: the caller's
        drop(unsafe { Arc::from_raw(task) });
    }
}

/// # Safety
/// `task` is a task the caller holds a reference to.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_task_wait(task: *const Task) {
    // SAFETY: the caller's
    unsafe { &*task }.wait()
}

/// 1 when the work was dropped without running, 0 when it had run or was let finish.
///
/// # Safety
/// `task` is a task the caller holds a reference to.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_task_cancel(task: *const Task) -> i32 {
    // SAFETY: the caller's
    unsafe { &*task }.cancel() as i32
}

/// A pool of `threads` threads, each calling `start` first. Never freed.
#[unsafe(no_mangle)]
pub extern "C" fn mullion_pool_new(threads: u32, background_threads: u32, start: Option<ThreadFn>) -> *const Pool {
    Box::into_raw(Box::new(Pool::new(threads, background_threads, start)))
}

/// Queues the task in `lane`; the pool holds a reference of its own until it has run it.
///
/// # Safety
/// `pool` is one `mullion_pool_new` gave, and `task` a task the caller holds a reference to.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_pool_submit(pool: *const Pool, task: *const Task, lane: u32) {
    // SAFETY: the caller's: the reference count is raised for the pool's own
    let task = unsafe {
        Arc::increment_strong_count(task);
        Arc::from_raw(task)
    };
    // SAFETY: the caller's
    unsafe { &*pool }.submit(task, lane)
}

/// A scheduler of `threads` threads, which grows to `max_threads`. Freed by `mullion_scheduler_free`.
///
/// # Safety
/// `functions` is readable, and its functions may be called from any thread until the scheduler is freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_scheduler_new(
    functions: *const SchedulerFns,
    threads: u32,
    max_threads: u32,
) -> *mut Scheduler {
    // SAFETY: the caller's
    Box::into_raw(Box::new(Scheduler::new(unsafe { *functions }, threads, max_threads)))
}

/// Ends its threads, each after the task it is running, and waits for them.
///
/// # Safety
/// `scheduler` is one `mullion_scheduler_new` gave, not used again, or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_scheduler_free(scheduler: *mut Scheduler) {
    if !scheduler.is_null() {
        // SAFETY: the caller's
        drop(unsafe { Box::from_raw(scheduler) });
    }
}

/// # Safety
/// `scheduler` is one `mullion_scheduler_new` gave; `task` is the caller's until the scheduler has marked it done.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_scheduler_submit(scheduler: *const Scheduler, task: Item) {
    // SAFETY: the caller's
    unsafe { &*scheduler }.submit(task)
}

/// # Safety
/// `scheduler` is one `mullion_scheduler_new` gave.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_scheduler_running_threads(scheduler: *const Scheduler) -> u64 {
    // SAFETY: the caller's
    unsafe { &*scheduler }.running_threads()
}

#[cfg(test)]
mod tests;
