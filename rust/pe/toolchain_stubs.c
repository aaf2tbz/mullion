/* What Rust's prebuilt standard libraries name of a toolchain other than the one Mullion's Windows side is built with.
 * With panic = "abort" (rust/Cargo.toml) nothing unwinds, so none of it is reached. To be rechecked with each Rust
 * release (tests: d3d11_bridge_rust). */

#if defined(__arm64ec__)

/* arm64ec-pc-windows-msvc is built for Microsoft's toolchain: the C++ runtime's type_info vtable, named by the code
 * that would catch a C++ exception while unwinding */
const void *mullion_msvc_type_info_vftable[2] __asm__("??_7type_info@@6B@") = {0, 0};

#elif defined(__i386__)

#include <stdlib.h>

/* i686-pc-windows-gnu unwinds with DWARF tables, and a MinGW-w64 GCC may unwind with setjmp/longjmp instead
 * (Homebrew's does), whose libgcc has no _Unwind_Resume */
__attribute__((weak, noreturn)) void
_Unwind_Resume(void *exception) {
  (void)exception;
  abort();
}

#endif
