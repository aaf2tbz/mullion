# Porting parts of Mullion to Rust

This is the plan for moving four parts of Mullion from C and C++ to Rust: the shader bytecode front end, the caches
and their record formats, the compile thread pools, and the sub-allocators' bookkeeping. It says what each part is
today, where the line between Rust and C++ falls, the order of the work, and what has to be true before each step's
C++ goes.

Rust goes where Mullion reads bytes it did not write (game bytecode, files on disk) or coordinates threads. C++ stays
where the code is built on LLVM's C++ API, on COM, or on hot paths that live by inlining. Nothing here changes what a
game sees.

## Where Rust code lives

Mullion has two halves, and each gets Rust its own way.

| Half | Built for | Rust targets | Rust code linked into |
|---|---|---|---|
| Mac | the Mac side of the cross build, and the native build | `aarch64-apple-darwin`, `x86_64-apple-darwin` | `winemetal.so`; `libmullion-native.dylib` |
| Windows, x86_64 | `build-win64.txt` (MinGW-w64 GCC) | `x86_64-pc-windows-gnu` | `winemetal.dll` |
| Windows, x86 | `build-win32.txt` (MinGW-w64 GCC) | `i686-pc-windows-gnu` | `winemetal.dll` |
| Windows, ARM64X | `build-arm64ec.txt` (llvm-mingw, `-marm64x`) | `arm64ec-pc-windows-msvc` and `aarch64-pc-windows-gnullvm`, one per half | `winemetal.dll` |

- **One home per half.** Every Windows module (`d3d11`, `d3d12`, `dxgi`, `mullion`) already links `winemetal.dll`, so
  all Windows-side Rust goes into it and is exported as C functions. One copy of Rust's standard library per process,
  not one per DLL.
- **C interfaces only.** Each crate has a hand-written C header beside it, in `rust/include`. No C++ or
  Rust types cross the line; structures that do are `#[repr(C)]` with size asserts on both sides.
- **`panic = "abort"`.** Nothing unwinds across the line.
- **No thread-locals or `std::thread::current` on exit paths.** At process exit the exiting thread's Rust
  thread-locals are gone, and std's channels and `thread::current` need them. The shader store's first write queue
  aborted every process at exit this way; its tests caught it, its types did not.
- **Logging** goes through Mullion's logger: the C side passes a log function at start, so Rust's messages land in the
  same log with the same levels.

## Phase 0: the Windows side's toolchain (done)

Phases 1 to 4 each need Rust in `winemetal.dll`, so this came first.

- **One workspace, `rust/`.** An image links one Rust static library: `rust/unix` is the Mac side's and `rust/pe`
  the Windows side's. The other crates are their parts. The native build has no `winemetal.dll`, so there the
  Windows side's Rust is linked with the Mac side's (the `windows-side` feature).
- **`rust/meson.build`** builds them with cargo: one library for the Mac side, and one for the Windows side per half
  (two for ARM64X, which `-marm64x` sorts by half at the link).
- **`rust/rust-toolchain.toml`** pins the Rust release and lists every target, so `rustup toolchain install` in
  `rust/` sets up any build, in CI too.
- **`rust/pe/toolchain_stubs.c`** gives what Rust's prebuilt standard libraries name of toolchains Mullion isn't
  built with. Neither is reached with `panic = "abort"`:
  - ARM64EC: MSVC's C++ `type_info` vtable (the `arm64ec-pc-windows-msvc` library is built for Microsoft's toolchain).
  - x86: `_Unwind_Resume` (the library unwinds with DWARF tables; Homebrew's MinGW-w64 GCC uses setjmp/longjmp).
- **`WMTRustSelfTest`** (`rust/pe/src/selftest.rs`) checks what the rest relies on inside `winemetal.dll`: the
  heap, threads, locks, and thread-local destructors, which run from the image's TLS callbacks. The test
  `d3d11_bridge_rust` runs it from the main thread and from threads that end.
- **`WMTRustSetLog`** sends Rust's messages to a function the C++ side gives.
- **CI:** a `test-rust` job (format, clippy, the crates' tests), and the toolchain in the setup action.

What was checked, and how:

| Build | Links | Self-test under Wine |
|---|---|---|
| ARM64X (llvm-mingw) | yes | `d3d11_bridge_rust` passes in the real builtin `winemetal.dll` (MetalSharp Wine, FEX) |
| x86_64 (GCC) | yes | passes in a plain DLL of the same libraries (x86_64 Wine); the full test needs CI's x86_64 LLVM |
| x86 (GCC) | yes | the same |
| native | yes | the crates' own tests |

Still open:

- **MetalSharp Wine's Mullion build** needs `rustup toolchain install` in `rust/` before it builds.
- **Dependencies** are fetched by cargo at build time. If a release build must work offline, vendor them
  (`cargo vendor`). Every dependency's licence must be compatible with the LGPL.
- **`winemetal.dll` now imports `ws2_32`, `userenv` and `bcryptprimitives`**, which Rust's standard library names
  whether or not Mullion uses them. Linking with `--gc-sections` would drop the unused ones; not tried yet.

## Phase 1: caches and their records

The lowest-risk part, and partly done.

### 1a. The shader store (done)

`rust/shader-cache` holds the SQLite store that converted shaders, reflection and replay records live
in. `cache.c` keeps the Objective-C objects the Windows side holds and calls the crate. Checked so far:

- 8 Rust tests, including 24 threads reading while writes queue, and a clean exit.
- `host_shader_store`, the store's existing contract test, passes unchanged.
- Real stores written by the C version read back byte for byte, through the real Objective-C classes.
- `winemetal.so` (ARM64EC cross build) and `libmullion-native.dylib` (native build) both link it, with Rust's own
  symbols kept private.

Left before merging: a game run with a cold and a warm cache, the full x86_64 build, and CI.

### 1b. Metal cache folder upkeep (Mac side, done)

`rust/shader-cache/src/metal_cache.rs` holds what `remove_archive_folders` and `limit_cache_folders` did in `cache.c`:
the folder's lock, the working folders of ended processes, and the daily limit on all programs' folders. Its tests
build folder trees and hold locks as a running process does. `d3d12_archive_folders` skips itself where Metal leaves
no working folder (macOS 27.3 here), so that test did not exercise it.

### 1c. Record formats (not ported)

Two record formats are written and read with `memcpy`: pipeline replay records (`d3d12_pipeline_replay.cpp`,
`Serialize` and `Make`) and reflection records (`mullion_shader_cache.cpp`).

This step was planned on the reading that nothing checked a replay record. That was wrong. Both formats end in a
SHA-1 of the record, checked before anything is read (`Prebuild`, `getReflection`), both readers check every length,
and reflection records carry a layout signature. A record damaged on disk is already dropped, not made. What a Rust
codec would add is a second description of `D3D12_GRAPHICS_PIPELINE_STATE_DESC` to keep in step with the first, and
enum range checks on values this build wrote itself. Not worth it; nothing was changed.

## Phase 2: the DXBC front end

The largest safety gain: this code reads bytecode that ships with games.

Today a DXBC shader goes through four layers:

1. `CDXBCParser` (`libs/DXBCParser/BlobContainer.cpp`): the container and its parts.
2. `CSignatureParser` and `CSignatureParser5` (`DXBCUtils.cpp`): input, output and patch signatures.
3. `CShaderCodeParser` and `CInstruction` (`ShaderBinary.cpp`): the token stream, decoded.
4. `readInstruction` (`airconv/dxbc_instructions.cpp`) and `read_control_flow` (`airconv/dxbc_converter_cfg.cpp`):
   Mullion's own instruction form and basic blocks, which the LLVM side builds IR from.

Layers 1 to 3 are a 7,100-line library from Microsoft. It is used on both halves: by airconv on the Mac, and by
Direct3D 11 and 12 on Windows (input layouts, pipeline creation, root signatures, state objects, stream output).

- **2a. Container and signatures (done).** The `dxbc` crate (`rust/dxbc`) reads layers 1 and 2. `CDXBCParser`,
  `CSignatureParser` and `CSignatureParser5` keep their names and methods and call it, so no call site changed. Mac
  callers link it; Windows modules call `winemetal.dll`'s `WMTDxbcContainerValid` and `WMTDxbcReadSignature`
  (`rust/include/mullion_dxbc.h` maps the names when built with `MULLION_DXBC_THROUGH_WINEMETAL`). The converter built
  as a Windows program (`build_airconv_for_windows`) links the Windows side's Rust itself.
  - It refuses what the C++ read out of bounds: a parameter table that starts outside its blob, counts whose size
    wraps 32 bits, and stream output parameters left over after the four streams.
  - Semantic names are always copied. `bForceStringReference` had no caller and is ignored.
  - Checked against the C++ it replaced on 5,687 shaders (the test corpus and a dumped game corpus): same verdict and
    same fields on every one, and on 4.5 million mutated copies everything the new reader accepts the old one reads
    identically. There was no switch for this step: the old readers are gone.
  - Still open: `DXBCGet*Signature` take the container's size from its own header
    (`ReadDXBCAssumingValidSize`). Their callers know the real length and should pass it.
- **2b. The token decoder (done).** `rust/dxbc/src/tokens.rs` decodes one instruction at a time into a `#[repr(C)]`
  `mullion_dxbc_instruction` (`rust/include/mullion_dxbc.h`). `CShaderCodeParser::ParseInstruction` calls it and fills
  the `CInstruction` it has always given, so `readInstruction` and its 2,200 lines of mapping did not change. Windows
  modules reach it through `WMTDxbcProgramTokens` and `WMTDxbcDecodeInstruction`.
  - The field masks and shifts (`rust/dxbc/src/format.rs`) are generated from Microsoft's header by
    `rust/dxbc/tools/gen_format.cpp`, which probes its `DECODE_` macros. Regenerate it; do not edit it.
  - The decoder reads nothing outside the program, and the converter gives the parser the code blob's size, so a
    program's length must be inside its blob. Refused: an opcode the format does not have, an instruction of length
    0 or one that passes the program's end, a function or interface table that is not what is left of its
    instruction, custom data past the program, and an index read from a register through more than 4 other indices.
    The old decoder read all of these out of bounds or looped.
  - A refused instruction ends the shader: the parser gives a nop, `Failed()` is true, and the converter refuses the
    shader (`Refuse`), as it does for other input it cannot take.
  - A shader message's operands (custom data of class `SHADER_MESSAGE`) are not decoded. Nothing read them.
  - Checked against the old decoder by `tests/host/instructions.cpp`: every instruction decoded by both and compared
    byte for byte, on programs of all 236 opcodes, and (given shader dumps as arguments) on 129 real DXBC programs
    with 20,000 mutated copies each: 46.6 million instructions, no difference, under the address sanitizer.
- **Tests, at each step:**
  - Both implementations decode the same input and are compared field by field (above).
  - The converter's AIR output must be byte-identical with either front end, so `AIRCONV_VERSION` does not change.
    For 2b: the 60 dumped DXBC shaders the `airconv` program converts alone (vertex, pixel and compute) give the same
    bytes with `MULLION_DXBC_RUST=0` and without. Hull, domain and geometry shaders are covered by the instruction
    comparison and by the `_dxbc` tests under Wine.
  - Random programs in the crate's own tests (`cargo test`): 200,000 of any tokens, read inside the program or
    refused. `cargo fuzz` targets, seeded from shader dumps, are still to add.
- **Switch-over for 2b:** both decoders ship for one release. `MULLION_DXBC_RUST=0` in the environment selects the
  old one (`ParseInstructionOld`), to tell a decoder difference from a converter bug. After that release
  `ParseInstructionOld`, `host_instructions` and the switch go, and with them the last of `libs/DXBCParser` that reads
  tokens itself.
- **2c, later and optional:** move `readInstruction`'s mapping into Rust as well.
- **Not in this plan: DXIL.** LLVM reads DXIL itself (`dxil_converter.cpp`, `parseBitcodeFile`), and the converter
  rewrites LLVM's IR in place. Replacing that would mean a new bitcode reader and IR. The real DXIL problem, malformed
  input reaching `report_fatal_error` and ending the game (`dxil_converter.cpp`, `dxil_pointee`), is fixed in C++ by
  returning errors.

## Phase 3: the compile thread pools

Two pools, built separately, with different rules:

| | Direct3D 11 (`mullion_tasks.hpp`) | Direct3D 12 (`d3d12_deferred_pipeline.hpp`) |
|---|---|---|
| Threads | 2, growing to 2× the CPUs | the CPUs minus one, fixed |
| Priority | `THREAD_PRIORITY_TIME_CRITICAL` | below normal; a background lane at lowest |
| Model | tasks with continuations (a task returns another to wait for) | queued pipelines; the first draw runs one itself if no thread has started it, or waits |

Done: both run on `rust/pe/src/pool.rs`, reached through `WMTTask*`, `WMTPool*` and `WMTScheduler*`.

- **`DeferredPipeline`** is a `Task` and Direct3D 12's threads a `Pool`. A task's work runs once, on a pool thread or
  on the first thread that waits; cancelling drops work that has not begun and waits for work under way. The task
  holds the function it runs, so a job nobody keeps is still made. The class keeps its `done_` flag, so a draw of a
  pipeline already made calls nothing.
- **`task_scheduler`** is a `Scheduler`: tasks whose run returns another task to wait for, with the same growth from
  2 threads to twice the CPUs.
- **The priorities did not change.** This was the decision to make, and it was made for no change: Direct3D 12's
  threads are below normal, lowest for the background lane, and Direct3D 11's are time-critical, as before. Each
  pool sets them through a function the C++ side gives, since `qos::Compile` and `qos::Background` go through the
  Wine bridge. So there are two pools of one implementation, not one pool. Merging them, or lowering Direct3D 11's
  priority, changes how games pace and needs the measurement below first.
- **Model checking with `loom`** (`rust/pe/src/pool/tests.rs`, run in CI with `--cfg loom`), under every interleaving
  of up to 3 preemptions:
  - a wait racing a pool thread, and two waits, for one task: run once, done when the wait returns
  - a cancel racing a pool thread: dropped once, and nothing of it under way afterwards
  - a task its owner let go, made by the pool
  - the background lane's cap, with the normal lane queued beside it
  - a Direct3D 11 task run again when what it needs is done, whichever was submitted first, with one thread and two
  - A lost wakeup put into the scheduler on purpose was found by the last of these.
- **Not measured:** pipeline waits (`MULLION_PIPELINE_WAITS=1`) and load times in a Direct3D 11 and a Direct3D 12
  game, before and after. The scheduling is the same; what is new is one call into `winemetal.dll` per queued
  pipeline and per first wait.
- A process may still end with work queued: Direct3D 12's pool is never destroyed.

## Phase 4: the sub-allocators' bookkeeping

What exists:

- **`RingBumpState`** (`mullion_ring_bump_allocator.hpp`): 8 instances, in the command queue (staging, temporary
  copies, argument buffers, CPU commands, reference tracking), the resource initializer and Direct3D 11 deferred
  contexts. A FIFO of blocks, reused once the GPU has passed their last use, and freed after 300 submissions unused.
- **`RecordingArena`** (`d3d12_recording_arena.hpp`): first-fit over a bitmap of blocks of reserved address space,
  for Direct3D 12 command recording.
- **`Allocation` reference counting** and `AllocationRefTracking`: per resource use, on the encoding path.
- **Descriptor heaps:** no allocator. The application places descriptors itself, and handles carry the heap's
  address in their bits, as Direct3D 12's handle model requires.

The plan ports only the bookkeeping. The storage (Metal buffers, address space) stays in C++.

- **4a. `RecordingArena` (done).** Which blocks are handed out is kept by `rust/pe/src/arena.rs`, under its own
  lock, and reached through `WMTArena*`. The class keeps the address space and turns bytes into blocks. It is called
  once per command list, not per draw. A run is now given back only whole and only if the arena gave it: anything
  else is refused and logged, where the C++ cleared whatever bits it was told to. The crate's tests check random
  acquires, releases and grows against the first-fit algorithm it replaced: the same runs, none overlapping, and an
  empty arena once all are released.
- **4b. `RingBumpState`'s core** becomes a Rust state machine over block numbers, sizes and submission numbers.
  C++ keeps the blocks themselves in a table indexed by those numbers. Property tests check that no block is reused
  before the GPU has passed its last use. It is called per upload and per argument-buffer chunk, so it merges only if
  a frame-time A/B on two games shows no difference beyond noise; otherwise it stays in C++.
- **Not ported:** descriptor heaps and `Allocation` reference counting. They are the hottest paths. A call across
  the C/Rust line can't be inlined, and CI builds the x86_64 and x86 Windows halves with GCC, so cross-language
  link-time optimisation isn't available there.

## Order and size

| Step | Half | Needs | Size | Payoff |
|---|---|---|---|---|
| 1a shader store | Mac | | done | concurrency checked by the compiler and tests |
| 0 Windows toolchain | Windows | | done | unblocks 1c, 2 (Windows callers), 3, 4 |
| 1b cache folder upkeep | Mac | 1a | done | small |
| 2a container and signatures | both | 0 for Windows callers | done | untrusted input |
| 2b token decoder | both | 2a | done | untrusted input, the largest part |
| 1c record formats | Windows | 0 | not ported | already checked by a SHA-1 and lengths |
| 3 compile pools | Windows | 0 | done | one implementation, model-checked |
| 4a recording arena | Windows | 0 | done | small |
| 4b ring allocator core | Windows | 0, 4a | not started | waits on a frame-time A/B in two games |

## Risks

- **The ARM64EC standard library is built for Microsoft's toolchain.** The `type_info` stub works today; a Rust
  release that needs more of MSVC's runtime would break the ARM64X build. The Rust version is pinned, and
  `d3d11_bridge_rust` is the check to pass before raising it.
- **Binary size:** each Windows half carries Rust's standard library, about 0.5 to 1.5 MB per half stripped. That is
  one copy per DLL, since everything goes into `winemetal.dll`.
- **Two implementations at once** during each switch-over. Each phase ends by deleting the C++ it replaces, or it
  doesn't count as done.
