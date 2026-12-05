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

#ifdef __cplusplus
}
#endif
