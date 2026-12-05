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

#ifdef __cplusplus
}
#endif
