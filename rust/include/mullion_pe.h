/* The Windows side's Rust (rust/pe), inside winemetal.dll. winemetal.dll exports these for the other modules through
 * its own functions (winemetal.h): nothing but winemetal.dll's C calls them directly. */
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* message is length bytes of UTF-8, not NUL-terminated, and the callee's only for the call; level is Mullion's
 * LogLevel */
typedef void (*mullion_rs_log_fn)(uint32_t level, const uint8_t *message, size_t length);
/* where Rust's messages go from now on; NULL is stderr */
void mullion_rs_set_log(mullion_rs_log_fn function);

/* heap, threads, locks, thread-local destructors: the bits that work */
#define MULLION_RS_SELFTEST_ALL 15u
uint32_t mullion_rs_selftest(void);

/* Which blocks of a piece of address space are handed out (rust/pe/src/arena.rs): RecordingArena's bookkeeping. Every
 * function may be called from any thread. */
struct mullion_arena;
/* `blocks` blocks, of which the first `usable` are handed out, one at least */
struct mullion_arena *mullion_arena_new(size_t blocks, size_t usable);
void mullion_arena_free(struct mullion_arena *arena);
/* how many blocks from the start are handed out */
size_t mullion_arena_usable(const struct mullion_arena *arena);
/* hands out the first `usable` blocks, no fewer than it did */
void mullion_arena_grow(const struct mullion_arena *arena, size_t usable);
/* the first `count` free blocks in one piece, one at least: 1 and the first of them, or 0 */
int32_t mullion_arena_acquire(const struct mullion_arena *arena, size_t count, size_t *first);
/* gives a run back whole: 0, and nothing changes, for a run the arena did not give */
int32_t mullion_arena_release(const struct mullion_arena *arena, size_t first, size_t count);

/* The compile threads (rust/pe/src/pool.rs). Every function may be called from any thread. */

/* what a draw will wait for, and what nothing waits for */
#define MULLION_LANE_NORMAL 0u
#define MULLION_LANE_BACKGROUND 1u

/* Work done once: by a pool thread, or by the first thread that waits for it when none has begun it. `run` gets the
 * lane a pool thread took it from, MULLION_LANE_NORMAL on a thread that waited. `drop` is called once: after `run`,
 * or in its place when the task is cancelled, or released by all without having run. */
struct mullion_task;
typedef void (*mullion_task_run_fn)(void *context, uint32_t lane);
typedef void (*mullion_task_drop_fn)(void *context);
/* one reference, which mullion_task_release gives back */
const struct mullion_task *mullion_task_new(mullion_task_run_fn run, mullion_task_drop_fn drop, void *context);
void mullion_task_release(const struct mullion_task *task);
/* the work is done when this returns: done here when no thread has begun it */
void mullion_task_wait(const struct mullion_task *task);
/* 1 when the work was dropped without running; 0 when it had run, or was under way and has finished */
int32_t mullion_task_cancel(const struct mullion_task *task);

/* `threads` threads, each calling `start` first, that run queued tasks: the normal lane first, and of the background
 * lane `background_threads` at a time. Never freed. */
struct mullion_pool;
const struct mullion_pool *mullion_pool_new(uint32_t threads, uint32_t background_threads, void (*start)(void));
/* the pool holds a reference of its own until it has run the task */
void mullion_pool_submit(const struct mullion_pool *pool, const struct mullion_task *task, uint32_t lane);

/* Direct3D 11's scheduler: tasks that may wait on one another. `run` returns the task when it is done, or another
 * task it must wait for, after which it is run again; a task is the caller's until `set_done` is called for it. */
struct mullion_scheduler;
struct mullion_scheduler_fns {
  void *(*run)(void *task);
  int32_t (*is_done)(void *task);
  void (*set_done)(void *task);
  void (*thread_start)(void);
};
/* `threads` threads, and one more whenever all are busy as a task comes, up to `max_threads` */
struct mullion_scheduler *mullion_scheduler_new(const struct mullion_scheduler_fns *functions, uint32_t threads,
                                                uint32_t max_threads);
/* ends its threads, each after the task it is running, and waits for them: what is queued is left */
void mullion_scheduler_free(struct mullion_scheduler *scheduler);
void mullion_scheduler_submit(const struct mullion_scheduler *scheduler, void *task);
uint64_t mullion_scheduler_running_threads(const struct mullion_scheduler *scheduler);

#ifdef __cplusplus
}
#endif
