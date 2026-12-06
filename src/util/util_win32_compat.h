#pragma once

#ifndef _WIN32

#include <windows.h>

#include "log/log.hpp"
#include <pthread.h>
#include <pthread/qos.h>
#include "util_win32_virtual.h"
#include "../mullion-native/mullion_native.h"

#define THREAD_PRIORITY_TIME_CRITICAL 15

// the pseudo-handles Windows gives, which name the caller's process and thread wherever a handle is taken
inline HANDLE GetCurrentProcess() {
  return (HANDLE)(LONG_PTR)-1;
}

inline HANDLE GetCurrentThread() {
  return (HANDLE)(LONG_PTR)-2;
}

inline DWORD GetCurrentProcessId() {
  mullion::Logger::warn("GetCurrentProcessId not implemented.");
  return 0;
}

inline BOOL ProcessIdToSessionId(DWORD pid, DWORD *id) {
  mullion::Logger::warn("ProcessIdToSessionId not implemented.");
  *id = 0;
  return FALSE;
}

// the calling thread's priority as its quality of service: time-critical work is interactive, work below normal is a
// utility's. another thread's cannot be set
inline BOOL SetThreadPriority(HANDLE hThread, int nPriority) {
  if (hThread != GetCurrentThread())
    return FALSE;
  qos_class_t qos = nPriority >= THREAD_PRIORITY_TIME_CRITICAL ? QOS_CLASS_USER_INTERACTIVE
                    : nPriority < 0                            ? QOS_CLASS_UTILITY
                                                               : QOS_CLASS_USER_INITIATED;
  return pthread_set_qos_class_self_np(qos, 0) == 0;
}

inline HANDLE GetModuleHandle(LPCSTR lpModuleName) {
  mullion::Logger::warn("GetModuleHandle not implemented.");
  return nullptr;
}

inline void ExitThread(DWORD dwExitCode) {
  mullion::Logger::warn("ExitThread not implemented.");
}

#define WM_SIZE 0

inline LONG SendMessage(HWND hWnd, UINT Msg, UINT_PTR wParam, LONG_PTR lParam) {
  mullion::Logger::warn("SendMessage not implemented.");
  return 0;
}

inline DWORD GetProcessId(HANDLE Process) {
  mullion::Logger::warn("GetProcessId not implemented.");
  return 0;
}

inline DWORD GetWindowThreadProcessId(HWND hWnd, LPDWORD lpdwProcessId) {
  mullion::Logger::warn("GetWindowThreadProcessId not implemented.");
  *lpdwProcessId = 0;
  return 0;
}

inline DWORD MAKELONG(WORD a, WORD b) {
  return (((DWORD)a) << 16) | ((DWORD)b);
}

typedef SECURITY_ATTRIBUTES *LPSECURITY_ATTRIBUTES;

inline HANDLE CreateSemaphore(LPSECURITY_ATTRIBUTES lpSemaphoreAttributes,
                              LONG                  lInitialCount,
                              LONG                  lMaximumCount,
                              LPCSTR                lpName) {
  mullion::Logger::warn("CreateSemaphore not implemented.");
  return nullptr;
}

inline BOOL ReleaseSemaphore(HANDLE hSemaphore,
                             LONG   lReleaseCount,
                             LPLONG lpPreviousCount) {
  mullion::Logger::warn("ReleaseSemaphore not implemented.");
  return FALSE;
}

extern "C" void *mullion_evt_duplicate(void *handle);

// a handle that may be an object's: not null, INVALID_HANDLE_VALUE or a pseudo-handle, which the event functions
// would read as one
inline bool mullion_win32_object(HANDLE h) {
  return uintptr_t(h) >= 0x10000 && uintptr_t(h) < uintptr_t(-0x10000);
}

// the handles there are natively are the embedder's events (dxmt_event_*): closed and duplicated as such
inline BOOL CloseHandle(HANDLE hObject) {
  if (!mullion_win32_object(hObject))
    return FALSE;
  dxmt_event_close(hObject);
  return TRUE;
}

inline BOOL DuplicateHandle(HANDLE   hSourceProcessHandle,
                            HANDLE   hSourceHandle,
                            HANDLE   hTargetProcessHandle,
                            LPHANDLE lpTargetHandle,
                            DWORD    dwDesiredAccess,
                            BOOL     bInheritHandle,
                            DWORD    dwOptions)
{
  HANDLE copy = mullion_win32_object(hSourceHandle) ? mullion_evt_duplicate(hSourceHandle) : nullptr;
  if (!copy)
    return FALSE;
  *lpTargetHandle = copy;
  return TRUE;
}

// Stand-ins with real behaviour: Mullion's own code reads clocks and thread ids through Win32, and signals the
// embedder's events (dxmt_event_*, src/winemetal/unix/mullion_native_event.c) with SetEvent

#include <errno.h>
#include <stdio.h>
#include <time.h>

#include <string>

typedef int64_t LONG64;
typedef uint64_t DWORD64;

inline DWORD GetCurrentThreadId() {
  uint64_t id = 0;
  pthread_threadid_np(nullptr, &id);
  return DWORD(id);
}

// 100 ns ticks, as Wine's QueryPerformanceCounter counts, of the clock mach_absolute_time reads
inline BOOL QueryPerformanceFrequency(LARGE_INTEGER *frequency) {
  frequency->QuadPart = 10'000'000;
  return TRUE;
}

inline BOOL QueryPerformanceCounter(LARGE_INTEGER *counter) {
  counter->QuadPart = int64_t(clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 100);
  return TRUE;
}

inline ULONGLONG GetTickCount64() {
  return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1'000'000;
}

inline BOOL SetEvent(HANDLE hEvent) {
  if (!mullion_win32_object(hEvent))
    return FALSE;
  dxmt_event_signal(hEvent);
  return TRUE;
}

inline BOOL ResetEvent(HANDLE hEvent) {
  if (!mullion_win32_object(hEvent))
    return FALSE;
  dxmt_event_clear(hEvent);
  return TRUE;
}

inline DWORD GetLastError() {
  return DWORD(errno);
}

// Constants Mullion's code tests against, with Windows' values

#ifndef MAX_PATH
#define MAX_PATH 260
#endif
#ifndef INVALID_HANDLE_VALUE
#define INVALID_HANDLE_VALUE ((HANDLE)(LONG_PTR)-1)
#endif
#ifndef GENERIC_READ
#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define GENERIC_EXECUTE 0x20000000u
#define GENERIC_ALL 0x10000000u
#endif
#ifndef PAGE_READWRITE
#define PAGE_READWRITE 0x04
#endif
#ifndef FILE_MAP_WRITE
#define FILE_MAP_COPY 0x0001
#define FILE_MAP_WRITE 0x0002
#define FILE_MAP_READ 0x0004
#define FILE_MAP_ALL_ACCESS 0x000f001f
#endif
#ifndef ERROR_ALREADY_EXISTS
#define ERROR_INVALID_HANDLE 6L
#define ERROR_ALREADY_EXISTS 183L
#endif
#define THREAD_PRIORITY_LOWEST (-2)
#define THREAD_PRIORITY_BELOW_NORMAL (-1)
#define THREAD_PRIORITY_NORMAL 0

// Win32 file mappings, which Mullion's cross-process sharing by name rides on: there are none natively, so a share
// made or opened through them fails as an unknown name would. An embedder shares through shm handles instead
// (d3d11_texture_shared_native.hpp)

inline HANDLE CreateFileMappingA(HANDLE, const SECURITY_ATTRIBUTES *, DWORD, DWORD, DWORD, LPCSTR) {
  mullion::Logger::warn("CreateFileMapping not implemented.");
  return nullptr;
}

inline HANDLE CreateFileMappingW(HANDLE, const SECURITY_ATTRIBUTES *, DWORD, DWORD, DWORD, LPCWSTR) {
  mullion::Logger::warn("CreateFileMapping not implemented.");
  return nullptr;
}

inline HANDLE OpenFileMappingA(DWORD, BOOL, LPCSTR) {
  return nullptr;
}

inline HANDLE OpenFileMappingW(DWORD, BOOL, LPCWSTR) {
  return nullptr;
}

inline LPVOID MapViewOfFile(HANDLE, DWORD, DWORD, DWORD, SIZE_T) {
  return nullptr;
}

inline BOOL UnmapViewOfFile(LPCVOID) {
  return FALSE;
}

inline void OutputDebugStringA(LPCSTR lpOutputString) {
  fputs(lpOutputString, stderr);
}

inline void DebugBreak() {
  __builtin_debugtrap();
}

#ifndef INFINITE
#define INFINITE 0xFFFFFFFFu
#endif

// Mullion's own events are the embedder's (dxmt_event_*), which Metal's shared event listener raises natively
inline HANDLE CreateEventW(LPSECURITY_ATTRIBUTES, BOOL bManualReset, BOOL bInitialState, LPCWSTR lpName) {
  if (lpName)
    mullion::Logger::warn("CreateEvent: named events not implemented, creating it unnamed.");
  return dxmt_event_create(bManualReset, bInitialState);
}

inline HANDLE CreateEventA(LPSECURITY_ATTRIBUTES lpEventAttributes, BOOL bManualReset, BOOL bInitialState,
                           LPCSTR lpName) {
  return CreateEventW(lpEventAttributes, bManualReset, bInitialState, lpName ? u"" : nullptr);
}

// an event's wait; anything else (a semaphore CreateSemaphore did not make) fails
inline DWORD WaitForSingleObject(HANDLE hHandle, DWORD dwMilliseconds) {
  if (!mullion_win32_object(hHandle))
    return WAIT_FAILED;
  uint64_t timeout = dwMilliseconds == INFINITE ? UINT64_MAX : uint64_t(dwMilliseconds) * 1'000'000;
  switch (dxmt_event_wait(hHandle, timeout)) {
  case MULLION_WAIT_SIGNALED:
    return WAIT_OBJECT_0;
  case MULLION_WAIT_TIMEOUT:
    return WAIT_TIMEOUT;
  default:
    return WAIT_FAILED;
  }
}

// Win32 windows, which there are none of natively: what asks after one finds no window
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)

inline BOOL GetWindowRect(HWND, RECT *lpRect) {
  *lpRect = {};
  return FALSE;
}

inline BOOL GetClientRect(HWND, RECT *lpRect) {
  *lpRect = {};
  return FALSE;
}

inline LONG GetWindowLongW(HWND, int) {
  return 0;
}

inline HWND GetDesktopWindow() {
  return nullptr;
}

inline BOOL IsIconic(HWND) {
  return FALSE;
}

inline void Sleep(DWORD dwMilliseconds) {
  struct timespec ts = {(time_t)(dwMilliseconds / 1000), (long)(dwMilliseconds % 1000) * 1000000};
  while (nanosleep(&ts, &ts) == -1 && errno == EINTR) {
  }
}

#ifndef MAKEFOURCC
#define MAKEFOURCC(ch0, ch1, ch2, ch3) \
  ((DWORD)(BYTE)(ch0) | ((DWORD)(BYTE)(ch1) << 8) | ((DWORD)(BYTE)(ch2) << 16) | ((DWORD)(BYTE)(ch3) << 24))
#endif

// the length of a string of WCHAR, which is char16_t natively, as wcslen's of Windows' wchar_t
inline size_t wcslen(const WCHAR *s) {
  return std::char_traits<WCHAR>::length(s);
}

#define ARRAYSIZE(a) (sizeof(a)/sizeof(*(a)))

#endif