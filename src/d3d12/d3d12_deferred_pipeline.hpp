#pragma once

#include "mullion_qos.hpp"
#include "thread.hpp"
#include "util_win32_compat.h"
#include "util_env.hpp"
#include "winemetal.h"
#include <atomic>
#include <functional>
#include <memory>

namespace mullion {

// a graphics pipeline's Metal pipeline, made on a compile thread. Creating a D3D12 pipeline converts its shaders, which
// is where what is wrong with them shows, and leaves to these threads Metal's own compile of the pipeline, the most of
// its cost, which a game creating its pipelines before it starts (an engine's pipeline precompile) waits on otherwise.
// The first draw of the pipeline waits for it, or makes it itself when no compile thread has begun it.
// MULLION_D3D12_DEFER_PIPELINES, read once: 0 makes them when the pipeline is created, for A/B runs; draw leaves them
// to the first draw of each, with no compile threads (d3d12_deferred_pipelines)
class DeferredPipeline {
public:
  // who makes it and when is the task's, in Rust (rust/pe/src/pool.rs): once, by a compile thread or the first that
  // waits, and `make` goes once it has run or the pipeline is cancelled. the task holds `make`, so a job no one keeps
  // is the compile threads' until it is made
  explicit DeferredPipeline(std::function<void()> make)
      : task_(WMTTaskNew(&Run, &Drop, new std::function<void()>(std::move(make)))) {}
  ~DeferredPipeline() { WMTTaskRelease(task_); }
  DeferredPipeline(const DeferredPipeline &) = delete;
  DeferredPipeline &operator=(const DeferredPipeline &) = delete;

  // the Metal pipeline is made: made now on this thread when no compile thread has begun it
  void
  Wait() {
    if (done_.load(std::memory_order_acquire))
      return;
    if (pipeline_waits::Enabled()) {
      auto start = std::chrono::steady_clock::now();
      WaitSlow();
      pipeline_waits::Waited(std::chrono::steady_clock::now() - start);
      return;
    }
    WaitSlow();
  }

public:
  // the pipeline it makes goes: a compile that has not begun is dropped, and one under way finished
  void
  Cancel() {
    WMTTaskCancel(task_);
    done_.store(true, std::memory_order_release);
  }

  static bool
  Enabled() {
    return Mode() != "0";
  }

  // what a queued pipeline is for: one a draw will wait for (the application's), or one nothing waits for, which the
  // compile threads take only when no other is queued, MULLION_BACKGROUND_COMPILE_THREADS (1) at a time, at background
  // priority (a MULLION_SPECIALIZE pipeline). What a background compile queues itself is background too
  enum class Priority { Normal, Background };

  // queue it for the compile threads: one fewer than the CPUs, below normal priority, so the threads that create and
  // draw keep theirs
  static void
  Queue(std::shared_ptr<DeferredPipeline> pipeline, Priority priority = Priority::Normal) {
    if (Mode() == "draw")
      return;
    if (InBackground())
      priority = Priority::Background;
    WMTPoolSubmit(Pool(), pipeline->task_, priority == Priority::Background ? WMT_LANE_BACKGROUND : WMT_LANE_NORMAL);
  }

private:
  void
  WaitSlow() {
    WMTTaskWait(task_);
    // the next wait does not ask
    done_.store(true, std::memory_order_release);
  }

  static const std::string &
  Mode() {
    static const std::string mode = env::getEnvVar("MULLION_D3D12_DEFER_PIPELINES");
    return mode;
  }

  static bool &
  InBackground() {
    static thread_local bool background = false;
    return background;
  }

  // the task's work, on a compile thread or the thread that waited. a compile thread that took it from the
  // background lane makes it at background priority
  static void
  Run(void *make, uint32_t lane) {
    bool background = lane == WMT_LANE_BACKGROUND;
    if (background) {
      SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
      qos::Background();
      InBackground() = true;
    }
    (*static_cast<std::function<void()> *>(make))();
    if (background) {
      InBackground() = false;
      CompileThread();
    }
  }

  // what `make` holds (the pipeline object it makes the Metal pipeline of) goes with it
  static void
  Drop(void *make) {
    delete static_cast<std::function<void()> *>(make);
  }

  static void
  CompileThread() {
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    qos::Compile();
  }

  // never destroyed: a process may end with pipelines still queued, which nothing waits for then
  static const mullion_pool *
  Pool() {
    static const mullion_pool *pool = [] {
      uint32_t background_threads = 1;
      if (auto value = env::getEnvVar("MULLION_BACKGROUND_COMPILE_THREADS"); !value.empty())
        background_threads = std::max(1, atoi(value.c_str()));
      return WMTPoolNew(std::max<uint32_t>(1, mullion::thread::hardware_concurrency() - 1), background_threads,
                        &CompileThread);
    }();
    return pool;
  }

  const mullion_task *task_;
  std::atomic_bool done_ = false;
};

} // namespace mullion
