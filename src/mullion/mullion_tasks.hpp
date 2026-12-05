#pragma once

#include "thread.hpp"
#include "util_win32_compat.h"
#include <type_traits>
#include "mullion_qos.hpp"
#include "winemetal.h"

namespace mullion {

template <typename Task> struct task_trait {
  Task run_task(Task task);
  bool get_done(Task task);
  void set_done(Task task);
};

// Threads that run tasks which may wait on one another: run_task gives the task back when it is done, or another it
// must wait for, after which it is run again. Two threads, and one more whenever all are busy as a task comes, up to
// twice the CPUs. Who runs what is kept in Rust (rust/pe/src/pool.rs, Scheduler)
template <typename Task> class task_scheduler {
  static_assert(std::is_pointer_v<Task>, "a task is a pointer");

public:
  void
  submit(Task task) {
    WMTSchedulerSubmit(scheduler_, task);
  }

  task_scheduler()
      : scheduler_(WMTSchedulerNew(&Run, &Done, &SetDone, &ThreadStart, 2,
                                   mullion::thread::hardware_concurrency() * 2)) {}
  // its threads end, each after the task it is running; what is queued is left
  ~task_scheduler() { WMTSchedulerFree(scheduler_); }
  task_scheduler(const task_scheduler &) = delete;
  task_scheduler &operator=(const task_scheduler &) = delete;

  uint64_t
  get_running_threads() {
    return WMTSchedulerRunningThreads(scheduler_);
  }

private:
  static void *
  Run(void *task) {
    return task_trait<Task>().run_task(static_cast<Task>(task));
  }
  static int32_t
  Done(void *task) {
    return task_trait<Task>().get_done(static_cast<Task>(task));
  }
  static void
  SetDone(void *task) {
    task_trait<Task>().set_done(static_cast<Task>(task));
  }
  static void
  ThreadStart() {
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    // its one use compiles D3D11 pipelines (d3d11_pipeline_cache.cpp)
    qos::Compile();
  }

  mullion_scheduler *scheduler_;
};

}; // namespace mullion
