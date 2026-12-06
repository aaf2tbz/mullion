//! Each test is a model: under loom (`--cfg loom`) it runs under every interleaving of its threads, and without it
//! once, on real threads.

use super::sync::{Arc, AtomicU64, Ordering};
use super::*;

#[cfg(loom)]
fn model(test: impl Fn() + Sync + Send + 'static) {
    let mut builder = loom::model::Builder::new();
    // every interleaving of up to this many preemptions
    builder.preemption_bound = Some(3);
    builder.check(test);
}

#[cfg(not(loom))]
fn model(test: impl Fn() + Sync + Send + 'static) {
    for _ in 0..200 {
        test();
    }
}

#[cfg(loom)]
use loom::thread::spawn;
#[cfg(not(loom))]
use std::thread::spawn;

/// what a task's functions count: runs, drops, how many run at once at most, and which lanes they were given
#[derive(Default)]
struct Counts {
    runs: AtomicU64,
    drops: AtomicU64,
    running: AtomicU64,
    most_running: AtomicU64,
    background_runs: AtomicU64,
}

unsafe extern "C" fn run(context: *mut c_void, lane: u32) {
    // SAFETY: a Counts the test keeps until its tasks are gone
    let counts = unsafe { &*(context as *const Counts) };
    let now = counts.running.fetch_add(1, Ordering::SeqCst) + 1;
    counts.most_running.fetch_max(now, Ordering::SeqCst);
    if lane == LANE_BACKGROUND {
        counts.background_runs.fetch_add(1, Ordering::SeqCst);
    }
    counts.runs.fetch_add(1, Ordering::SeqCst);
    counts.running.fetch_sub(1, Ordering::SeqCst);
}

unsafe extern "C" fn dropped(context: *mut c_void) {
    // SAFETY: as in run
    unsafe { &*(context as *const Counts) }.drops.fetch_add(1, Ordering::SeqCst);
}

fn task(counts: &Arc<Counts>) -> Arc<Task> {
    Task::new(run, dropped, Arc::as_ptr(counts) as *mut c_void)
}

fn runs(counts: &Counts) -> (u64, u64) {
    (counts.runs.load(Ordering::SeqCst), counts.drops.load(Ordering::SeqCst))
}

#[test]
fn a_wait_and_a_pool_thread_run_a_task_once() {
    model(|| {
        let counts = Arc::new(Counts::default());
        let pool = Pool::new(1, 1, None);
        let task = task(&counts);
        pool.submit(task.clone(), LANE_NORMAL);
        task.wait();
        // done when the wait returns, whoever ran it
        assert_eq!(runs(&counts), (1, 1));
        pool.close();
        assert_eq!(runs(&counts), (1, 1));
    });
}

#[test]
fn two_waits_run_a_task_once() {
    model(|| {
        let counts = Arc::new(Counts::default());
        let task = task(&counts);
        let other = {
            let (task, counts) = (task.clone(), counts.clone());
            spawn(move || {
                task.wait();
                assert_eq!(runs(&counts), (1, 1));
            })
        };
        task.wait();
        assert_eq!(runs(&counts), (1, 1));
        other.join().unwrap();
    });
}

#[test]
fn a_cancelled_task_is_dropped_once_and_not_run_after() {
    model(|| {
        let counts = Arc::new(Counts::default());
        let pool = Pool::new(1, 1, None);
        let task = task(&counts);
        pool.submit(task.clone(), LANE_NORMAL);
        let cancelled = task.cancel();
        // dropped without running, or run to its end: nothing of it is under way now
        assert_eq!(runs(&counts), (if cancelled { 0 } else { 1 }, 1));
        pool.close();
        assert_eq!(runs(&counts), (if cancelled { 0 } else { 1 }, 1));
        // and a wait for it returns
        task.wait();
        assert!(!task.cancel());
    });
}

#[test]
fn a_task_no_one_ran_is_dropped_with_its_last_reference() {
    model(|| {
        let counts = Arc::new(Counts::default());
        drop(task(&counts));
        assert_eq!(runs(&counts), (0, 1));
    });
}

#[test]
fn the_pool_holds_a_task_its_owner_let_go() {
    model(|| {
        let counts = Arc::new(Counts::default());
        let pool = Pool::new(1, 1, None);
        pool.submit(task(&counts), LANE_BACKGROUND);
        pool.close();
        assert_eq!(runs(&counts), (1, 1));
        assert_eq!(counts.background_runs.load(Ordering::SeqCst), 1);
    });
}

#[test]
fn background_tasks_run_one_at_a_time() {
    model(|| {
        let background = Arc::new(Counts::default());
        let normal = Arc::new(Counts::default());
        let pool = Pool::new(2, 1, None);
        pool.submit(task(&background), LANE_BACKGROUND);
        pool.submit(task(&background), LANE_BACKGROUND);
        pool.submit(task(&normal), LANE_NORMAL);
        pool.close();
        assert_eq!(runs(&background), (2, 2));
        assert_eq!(background.most_running.load(Ordering::SeqCst), 1);
        assert_eq!(background.background_runs.load(Ordering::SeqCst), 2);
        assert_eq!(runs(&normal), (1, 1));
        assert_eq!(normal.background_runs.load(Ordering::SeqCst), 0);
    });
}

/// Direct3D 11's tasks: each done after its dependency, if it has one
struct Item11 {
    needs: Option<usize>,
    done: AtomicBool,
    runs: AtomicU64,
}

struct Items(Vec<Item11>);

static ITEMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// the tests that use ITEMS, one at a time
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn items() -> &'static Items {
    // SAFETY: set by the test for as long as its scheduler lives
    unsafe { &*(ITEMS.load(std::sync::atomic::Ordering::SeqCst) as *const Items) }
}

/// a task is its index and one, so that none is NULL
unsafe extern "C" fn run11(task: Item) -> Item {
    let item = &items().0[task as usize - 1];
    assert!(!item.done.load(Ordering::SeqCst), "run after it was done");
    item.runs.fetch_add(1, Ordering::SeqCst);
    match item.needs {
        Some(needs) if !items().0[needs].done.load(Ordering::SeqCst) => (needs + 1) as Item,
        _ => task,
    }
}

unsafe extern "C" fn is_done11(task: Item) -> i32 {
    items().0[task as usize - 1].done.load(Ordering::SeqCst) as i32
}

unsafe extern "C" fn set_done11(task: Item) {
    let item = &items().0[task as usize - 1];
    if let Some(needs) = item.needs {
        assert!(items().0[needs].done.load(Ordering::SeqCst), "done before what it needs");
    }
    assert!(!item.done.swap(true, Ordering::SeqCst), "done twice");
}

const FUNCTIONS: SchedulerFns =
    SchedulerFns { run: run11, is_done: is_done11, set_done: set_done11, thread_start: None };

fn scheduled(needs: &[Option<usize>], order: &[usize], threads: u32) {
    let items = Items(
        needs.iter().map(|&needs| Item11 { needs, done: AtomicBool::new(false), runs: AtomicU64::new(0) }).collect(),
    );
    ITEMS.store(&items as *const Items as usize, std::sync::atomic::Ordering::SeqCst);
    let scheduler = Scheduler::new(FUNCTIONS, threads, threads);
    for &task in order {
        scheduler.submit((task + 1) as Item);
    }
    // a task is done once the threads have nothing left: wait as Direct3D 11 does, on the tasks' own flags
    while !items.0.iter().all(|item| item.done.load(Ordering::SeqCst)) {
        #[cfg(loom)]
        loom::thread::yield_now();
        #[cfg(not(loom))]
        std::thread::yield_now();
    }
    drop(scheduler);
    for item in &items.0 {
        // once, and once more for each time it found what it needs not done
        let runs = item.runs.load(Ordering::SeqCst);
        assert!(runs == 1 || (item.needs.is_some() && runs == 2), "{runs} runs");
    }
}

#[test]
fn a_task_is_run_again_when_what_it_needs_is_done() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // the task that waits is submitted first, and after
    model(|| scheduled(&[Some(1), None], &[0, 1], 1));
    model(|| scheduled(&[Some(1), None], &[1, 0], 1));
}

#[test]
fn threads_do_not_lose_a_task_that_waits() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // one thread finishes what the other's task has just asked for
    model(|| scheduled(&[Some(1), None], &[0, 1], 2));
}

#[cfg(not(loom))]
#[test]
fn many_tasks_wait_on_one_another() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // each on the one after it, and two on the last
    let mut needs: Vec<Option<usize>> = (0..40).map(|task| Some(task + 1)).collect();
    needs.extend([None, Some(40), Some(40)]);
    let order: Vec<usize> = (0..needs.len()).collect();
    for threads in [1, 2, 8] {
        scheduled(&needs, &order, threads);
    }
}

#[cfg(not(loom))]
#[test]
fn a_scheduler_starts_threads_while_all_are_busy() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let items =
        Items((0..64).map(|_| Item11 { needs: None, done: AtomicBool::new(false), runs: AtomicU64::new(0) }).collect());
    ITEMS.store(&items as *const Items as usize, std::sync::atomic::Ordering::SeqCst);
    let scheduler = Scheduler::new(FUNCTIONS, 1, 4);
    for task in 0..items.0.len() {
        scheduler.submit((task + 1) as Item);
    }
    while !items.0.iter().all(|item| item.done.load(Ordering::SeqCst)) {
        std::thread::yield_now();
    }
    assert!(lock(&scheduler.shared.queues).threads.len() <= 4);
    drop(scheduler);
}
