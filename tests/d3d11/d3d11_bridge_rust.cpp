// contract: Rust's standard library works inside winemetal.dll, a DLL Wine loads as a builtin (docs/RUST.md): the
// heap, threads, locks and thread-local destructors, which on Windows run from the image's TLS callbacks. the bridge's
// Rust takes them for granted. checked from the main thread and from one that ends before the process does, and its
// messages reach the function they are given.
#include "d3d11_test.hpp"
#include "../../src/winemetal/Metal.hpp"
#include <atomic>
#include <string>
#include <thread>

static std::atomic<unsigned> logged;

int
main() {
  auto run = [] {
    step("Rust self-test on thread %lu", GetCurrentThreadId());
    auto passed = WMTRustSelfTest();
    expect(passed == WMT_RUST_SELFTEST_ALL, "the parts that work are %#x, want %#x", passed, WMT_RUST_SELFTEST_ALL);
  };
  run();
  std::thread(run).join();
  // again, now that threads that ran Rust have ended
  run();
  step("log function");
  WMTRustSetLog([](uint32_t, const uint8_t *, size_t) { logged++; });
  WMTRustSetLog(nullptr);
  return verdict();
}
