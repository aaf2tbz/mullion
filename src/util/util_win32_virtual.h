#pragma once

// Win32 virtual memory for native builds, over mmap: the reservations Mullion's D3D12 records into and keeps its
// descriptors and write-watched heaps in, and the queries ID3D12Device3::OpenExistingHeapFromAddress makes of an
// application's memory. Included by util_win32_compat.h.

#ifndef _WIN32

#include <windows.h>

#include <mach/mach.h>
#include <mach/mach_vm.h>
#include <sys/mman.h>
#include <unistd.h>

#include <map>
#include <mutex>

typedef ULONG_PTR DWORD_PTR;

#define MEM_COMMIT 0x00001000
#define MEM_RESERVE 0x00002000
#define MEM_DECOMMIT 0x00004000
#define MEM_RELEASE 0x00008000
#define MEM_FREE 0x00010000
#define MEM_PRIVATE 0x00020000
#define MEM_MAPPED 0x00040000
#define MEM_RESET 0x00080000
#define MEM_WRITE_WATCH 0x00200000

#define PAGE_NOACCESS 0x01
#define PAGE_READONLY 0x02
#ifndef PAGE_READWRITE
#define PAGE_READWRITE 0x04
#endif
#define PAGE_EXECUTE 0x10
#define PAGE_EXECUTE_READ 0x20
#define PAGE_EXECUTE_READWRITE 0x40
#define PAGE_GUARD 0x100

typedef struct SYSTEM_INFO {
  union {
    DWORD dwOemId;
    struct {
      WORD wProcessorArchitecture;
      WORD wReserved;
    };
  };
  DWORD dwPageSize;
  LPVOID lpMinimumApplicationAddress;
  LPVOID lpMaximumApplicationAddress;
  DWORD_PTR dwActiveProcessorMask;
  DWORD dwNumberOfProcessors;
  DWORD dwProcessorType;
  DWORD dwAllocationGranularity;
  WORD wProcessorLevel;
  WORD wProcessorRevision;
} SYSTEM_INFO, *LPSYSTEM_INFO;

typedef struct MEMORY_BASIC_INFORMATION {
  PVOID BaseAddress;
  PVOID AllocationBase;
  DWORD AllocationProtect;
  SIZE_T RegionSize;
  DWORD State;
  DWORD Protect;
  DWORD Type;
} MEMORY_BASIC_INFORMATION, *PMEMORY_BASIC_INFORMATION;

namespace mullion::win32 {

// the reservations VirtualAlloc made, by base, with their lengths: munmap needs the length VirtualFree is not given
struct Reservations {
  std::mutex mutex;
  std::map<uintptr_t, size_t> lengths;
};

inline Reservations &
reservations() {
  static Reservations *instance = new Reservations; // left for the process's end
  return *instance;
}

inline int
protection(DWORD protect) {
  switch (protect & 0xff) {
  case PAGE_NOACCESS:
    return PROT_NONE;
  case PAGE_READONLY:
    return PROT_READ;
  case PAGE_EXECUTE:
  case PAGE_EXECUTE_READ:
    return PROT_READ | PROT_EXEC;
  case PAGE_EXECUTE_READWRITE:
    return PROT_READ | PROT_WRITE | PROT_EXEC;
  default:
    return PROT_READ | PROT_WRITE;
  }
}

inline DWORD
win32Protection(vm_prot_t prot) {
  if (!(prot & VM_PROT_READ))
    return PAGE_NOACCESS;
  if (prot & VM_PROT_EXECUTE)
    return prot & VM_PROT_WRITE ? PAGE_EXECUTE_READWRITE : PAGE_EXECUTE_READ;
  return prot & VM_PROT_WRITE ? PAGE_READWRITE : PAGE_READONLY;
}

} // namespace mullion::win32

// Windows' granularity of reservations, 64 KiB; pages are the system's
inline void
GetSystemInfo(LPSYSTEM_INFO info) {
  *info = {};
  info->wProcessorArchitecture = 12; // PROCESSOR_ARCHITECTURE_ARM64
  info->dwPageSize = DWORD(getpagesize());
  info->lpMinimumApplicationAddress = (LPVOID)0x10000;
  info->lpMaximumApplicationAddress = (LPVOID)0x7ffffffeffffull;
  long cpus = sysconf(_SC_NPROCESSORS_ONLN);
  info->dwNumberOfProcessors = cpus > 0 ? DWORD(cpus) : 1;
  info->dwActiveProcessorMask = info->dwNumberOfProcessors >= 64 ? ~DWORD_PTR(0)
                                                                  : (DWORD_PTR(1) << info->dwNumberOfProcessors) - 1;
  info->dwAllocationGranularity = 0x10000;
}

// a new reservation (MEM_RESERVE, committed or not: mmap's pages are the system's until they are written), or a
// commit of pages of one, which are already there. write watching is not kept: nothing reads it back
inline LPVOID
VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect) {
  if (!size)
    return nullptr;
  size_t page = getpagesize();
  size_t length = (size + page - 1) & ~(page - 1);
  if (address && !(type & MEM_RESERVE)) {
    // MEM_COMMIT within a reservation
    uintptr_t start = uintptr_t(address) & ~(page - 1);
    return mprotect((void *)start, length, mullion::win32::protection(protect)) ? nullptr : address;
  }
  void *base = mmap(address, length, mullion::win32::protection(protect), MAP_PRIVATE | MAP_ANON, -1, 0);
  if (base == MAP_FAILED)
    return nullptr;
  if (address && base != address) {
    munmap(base, length);
    return nullptr;
  }
  auto &r = mullion::win32::reservations();
  std::lock_guard lock(r.mutex);
  r.lengths[uintptr_t(base)] = length;
  return base;
}

inline BOOL
VirtualFree(LPVOID address, SIZE_T size, DWORD type) {
  if (!address)
    return FALSE;
  if (type & MEM_RELEASE) {
    auto &r = mullion::win32::reservations();
    size_t length;
    {
      std::lock_guard lock(r.mutex);
      auto found = r.lengths.find(uintptr_t(address));
      // "If the dwFreeType parameter is MEM_RELEASE, this parameter must be 0", and the address a reservation's base
      if (size || found == r.lengths.end())
        return FALSE;
      length = found->second;
      r.lengths.erase(found);
    }
    return munmap(address, length) == 0;
  }
  if (type & MEM_DECOMMIT) {
    // the pages go back to the system, and read as zero when committed again
    return madvise(address, size, MADV_FREE_REUSABLE) == 0 || madvise(address, size, MADV_DONTNEED) == 0;
  }
  return FALSE;
}

// the region `address` is in. a reservation VirtualAlloc made is its own allocation; any other memory's allocation
// is the VM region that holds it, as far as the system says
inline SIZE_T
VirtualQuery(LPCVOID address, PMEMORY_BASIC_INFORMATION info, SIZE_T length) {
  if (!info || length < sizeof(*info))
    return 0;
  mach_vm_address_t region = mach_vm_address_t(uintptr_t(address));
  mach_vm_size_t size = 0;
  vm_region_basic_info_data_64_t basic;
  mach_msg_type_number_t count = VM_REGION_BASIC_INFO_COUNT_64;
  mach_port_t object = MACH_PORT_NULL;
  if (mach_vm_region(mach_task_self(), &region, &size, VM_REGION_BASIC_INFO_64, (vm_region_info_t)&basic, &count,
                     &object) != KERN_SUCCESS)
    return 0;
  size_t page = getpagesize();
  uintptr_t at = uintptr_t(address) & ~(page - 1);
  *info = {};
  if (region > at) {
    // a gap before the next region
    info->BaseAddress = (PVOID)at;
    info->RegionSize = SIZE_T(region - at);
    info->State = MEM_FREE;
    info->Protect = PAGE_NOACCESS;
    return sizeof(*info);
  }
  uintptr_t allocation = uintptr_t(region);
  {
    auto &r = mullion::win32::reservations();
    std::lock_guard lock(r.mutex);
    auto found = r.lengths.upper_bound(at);
    if (found != r.lengths.begin() && (--found)->first + found->second > at)
      allocation = found->first;
  }
  info->BaseAddress = (PVOID)at;
  info->AllocationBase = (PVOID)allocation;
  info->AllocationProtect = mullion::win32::win32Protection(basic.max_protection);
  info->RegionSize = SIZE_T(region + size - at);
  info->State = MEM_COMMIT;
  info->Protect = mullion::win32::win32Protection(basic.protection);
  info->Type = basic.shared ? MEM_MAPPED : MEM_PRIVATE;
  return sizeof(*info);
}

#endif
