#pragma once
#include "winemetal.h"
#include <algorithm>
#include <optional>
#ifdef _WIN32
#include <windef.h>
#include <winbase.h>
#else
#include "util_win32_compat.h"
#endif

namespace mullion {

// address space a device's command allocators record into, handed out in runs of blocks: a list has room for whatever
// it records, an allocator holds what its lists recorded and, for some Resets, what its lists before them did
// (MTLD3D12CommandAllocatorImpl::Cursor), and everything recorded is at an offset into one piece, which the words
// and addresses in it rely on. the pages are the system's until they are written. it is
// the device's, not each allocator's: address space counts as a process's committed memory where Wine reports it,
// and an application that sees itself far over its memory stops loading what it shows
class RecordingArena {
public:
  struct Run {
    size_t offset, length;
  };
  // a sixteenth of the process's address space at most
  static constexpr size_t kSize = std::min<size_t>(size_t(1) << 30, SIZE_MAX / 16 + 1);

  void *base = nullptr;

  ~RecordingArena() {
    if (base)
      VirtualFree(base, 0, MEM_RELEASE);
    WMTArenaFree(blocks_);
  }

  // blocks are what the system gives address space in. the first `usable` bytes of it are handed out until Grow
  bool
  Initialize(size_t usable = kSize) {
    if (base)
      return true;
    SYSTEM_INFO system;
    GetSystemInfo(&system);
    block_ = system.dwAllocationGranularity;
    if (!blocks_)
      blocks_ = WMTArenaNew(kSize / block_, usable / block_);
    return (base = VirtualAlloc(nullptr, kSize, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE));
  }

  // how much of it from its start is handed out
  size_t
  Usable() {
    return blocks_ ? WMTArenaUsable(blocks_) * block_ : 0;
  }

  // hands out the first `usable` bytes, no fewer than it did
  void
  Grow(size_t usable) {
    if (blocks_)
      WMTArenaGrow(blocks_, usable / block_);
  }

  // the first whole blocks in one piece that hold `bytes`, of those handed out
  std::optional<Run>
  Acquire(size_t bytes) {
    if (!blocks_)
      return {};
    size_t count = std::max<size_t>(bytes + block_ - 1, block_) / block_, first;
    if (!WMTArenaAcquire(blocks_, count, &first))
      return {};
    return Run{first * block_, count * block_};
  }

  // a run Acquire gave, whole
  void
  Release(const Run &run) {
    if (blocks_)
      WMTArenaRelease(blocks_, run.offset / block_, run.length / block_);
  }

private:
  size_t block_ = 0;
  // which blocks are handed out is kept in Rust (rust/pe/src/arena.rs), under its own lock
  mullion_arena *blocks_ = nullptr;
};

} // namespace mullion
