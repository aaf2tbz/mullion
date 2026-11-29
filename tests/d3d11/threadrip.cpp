// says where the threads of a running program are, from inside its prefix, when a stack walk cannot:
// threadrip.exe <the program's file name or its process id> [a part of the threads' names, or *] [samples] [ms apart].
// it stops each thread a moment, takes its context and lets it go on; it does not attach as a debugger. a line says
// the thread's id and name, then its instruction as the module and the offset in it, its registers, the code bytes
// around the instruction and the values on its stack that point into a module, most of them return addresses.
// where.exe walks the frames by their unwind information; a thread that spins in code a translator made (FEX's JIT)
// has a context of the guest's instruction but often frames no walk can climb, and samples a moment apart give the
// range of the loop it spins in
#include <windows.h>

#include <psapi.h>
#include <tlhelp32.h>

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

typedef HRESULT(WINAPI *GetThreadDescriptionFunction)(HANDLE, PWSTR *);

struct Module {
  ULONG_PTR base, end;
  std::string name;
};

static std::vector<Module> modules;

static void
LoadModules(HANDLE process) {
  HMODULE handles[1024];
  DWORD needed = 0;
  if (!EnumProcessModulesEx(process, handles, sizeof(handles), &needed, LIST_MODULES_ALL))
    return;
  for (DWORD i = 0; i < needed / sizeof(HMODULE) && i < ARRAYSIZE(handles); i++) {
    MODULEINFO info;
    char name[MAX_PATH];
    if (!GetModuleInformation(process, handles[i], &info, sizeof(info)))
      continue;
    if (!GetModuleBaseNameA(process, handles[i], name, sizeof(name)))
      strcpy(name, "?");
    ULONG_PTR base = ULONG_PTR(info.lpBaseOfDll);
    modules.push_back({base, base + info.SizeOfImage, name});
  }
}

static const Module *
ModuleOf(ULONG_PTR address) {
  for (const Module &module : modules)
    if (address >= module.base && address < module.end)
      return &module;
  return nullptr;
}

static void
PrintAddress(const char *label, ULONG_PTR address) {
  if (const Module *module = ModuleOf(address))
    printf("%s %016llx  %s+0x%llx\n", label, (unsigned long long)address, module->name.c_str(),
           (unsigned long long)(address - module->base));
  else
    printf("%s %016llx\n", label, (unsigned long long)address);
}

// a launcher and its game can have one file name: of the processes of that name, the one with the most threads
static DWORD
FindProcess(const char *target) {
  char *end;
  unsigned long id = strtoul(target, &end, 0);
  if (*target && !*end)
    return DWORD(id);
  HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
  if (snapshot == INVALID_HANDLE_VALUE)
    return 0;
  PROCESSENTRY32 entry = {};
  entry.dwSize = sizeof(entry);
  DWORD found = 0, most = 0;
  for (BOOL ok = Process32First(snapshot, &entry); ok; ok = Process32Next(snapshot, &entry))
    if (!_stricmp(entry.szExeFile, target) && entry.cntThreads >= most)
      most = entry.cntThreads, found = entry.th32ProcessID;
  CloseHandle(snapshot);
  return found;
}

static void
Sample(HANDLE process, DWORD id, const char *name) {
  HANDLE thread = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, FALSE, id);
  CONTEXT context = {};
  context.ContextFlags = CONTEXT_FULL;
  const char *refused = !thread ? "OpenThread" : SuspendThread(thread) == DWORD(-1) ? "SuspendThread"
                                             : !GetThreadContext(thread, &context) ? "GetThreadContext" : nullptr;
  if (refused) {
    printf("thread %04lx %s: %s, error %lu\n", id, name, refused, GetLastError());
    if (thread) {
      if (strcmp(refused, "SuspendThread"))
        ResumeThread(thread);
      CloseHandle(thread);
    }
    return;
  }
#ifdef __i386__
  ULONG_PTR pc = context.Eip, sp = context.Esp;
#elif defined(__aarch64__) && !defined(__arm64ec__)
  ULONG_PTR pc = context.Pc, sp = context.Sp;
#else
  ULONG_PTR pc = context.Rip, sp = context.Rsp;
#endif
  // read while the thread stands still, printed after it goes on
  unsigned char code[64];
  ULONG_PTR stack[64];
  SIZE_T code_size = 0, stack_size = 0;
  if (!ReadProcessMemory(process, reinterpret_cast<void *>(pc - 32), code, sizeof(code), &code_size))
    code_size = 0;
  if (!ReadProcessMemory(process, reinterpret_cast<void *>(sp), stack, sizeof(stack), &stack_size))
    stack_size = 0;
  ResumeThread(thread);
  CloseHandle(thread);

  printf("thread %04lx %s\n", id, name);
  PrintAddress("  pc", pc);
#ifdef __i386__
  printf("  esp %08lx eax %08lx ebx %08lx ecx %08lx edx %08lx esi %08lx edi %08lx ebp %08lx\n", context.Esp,
         context.Eax, context.Ebx, context.Ecx, context.Edx, context.Esi, context.Edi, context.Ebp);
#elif defined(__aarch64__) && !defined(__arm64ec__)
  printf("  sp %016llx fp %016llx lr %016llx x0 %016llx x1 %016llx x2 %016llx\n", context.Sp, context.Fp,
         context.Lr, context.X0, context.X1, context.X2);
#else
  printf("  rsp %016llx rax %016llx rbx %016llx rcx %016llx rdx %016llx\n", context.Rsp, context.Rax, context.Rbx,
         context.Rcx, context.Rdx);
  printf("  rsi %016llx rdi %016llx rbp %016llx r8 %016llx r9 %016llx\n", context.Rsi, context.Rdi, context.Rbp,
         context.R8, context.R9);
#endif
  if (code_size) {
    printf("  code at pc-0x20:");
    for (SIZE_T i = 0; i < code_size; i++)
      printf("%s%02x", i % 16 ? " " : "\n    ", code[i]);
    printf("\n");
  }
  for (SIZE_T i = 0; i < stack_size / sizeof(ULONG_PTR); i++)
    if (ModuleOf(stack[i])) {
      char label[32];
      snprintf(label, sizeof(label), "  [sp+0x%03x]", unsigned(i * sizeof(ULONG_PTR)));
      PrintAddress(label, stack[i]);
    }
}

int
main(int argc, char **argv) {
  if (argc < 2) {
    fprintf(stderr, "usage: threadrip <file name or process id> [thread name|*] [samples] [ms apart]\n");
    return 2;
  }
  const char *filter = argc > 2 && strcmp(argv[2], "*") ? argv[2] : nullptr;
  int samples = argc > 3 ? atoi(argv[3]) : 1, apart = argc > 4 ? atoi(argv[4]) : 500;
  // Windows 10 1607 and later
  auto describe = reinterpret_cast<GetThreadDescriptionFunction>(
      reinterpret_cast<void *>(GetProcAddress(GetModuleHandleA("kernelbase.dll"), "GetThreadDescription")));
  DWORD id = FindProcess(argv[1]);
  HANDLE process = id ? OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, FALSE, id) : nullptr;
  if (!process) {
    fprintf(stderr, "no process %s (error %lu)\n", argv[1], GetLastError());
    return 1;
  }
  LoadModules(process);
  printf("process %s, id %04lx, %zu modules\n", argv[1], id, modules.size());
  for (const Module &module : modules)
    if (module.name.size() > 4 && !_stricmp(module.name.c_str() + module.name.size() - 4, ".exe"))
      printf("  %s at %016llx\n", module.name.c_str(), (unsigned long long)module.base);
  for (int sample = 0; sample < samples; sample++) {
    HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    THREADENTRY32 entry = {};
    entry.dwSize = sizeof(entry);
    printf("--- sample %d\n", sample + 1);
    for (BOOL ok = Thread32First(snapshot, &entry); ok; ok = Thread32Next(snapshot, &entry)) {
      if (entry.th32OwnerProcessID != id)
        continue;
      char name[256] = "";
      if (describe)
        if (HANDLE thread = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, FALSE, entry.th32ThreadID)) {
          PWSTR wide = nullptr;
          if (SUCCEEDED(describe(thread, &wide)) && wide) {
            WideCharToMultiByte(CP_UTF8, 0, wide, -1, name, sizeof(name), nullptr, nullptr);
            LocalFree(wide);
          }
          CloseHandle(thread);
        }
      if (filter && !strstr(name, filter))
        continue;
      Sample(process, entry.th32ThreadID, name);
    }
    CloseHandle(snapshot);
    fflush(stdout);
    if (sample + 1 < samples)
      Sleep(apart);
  }
  CloseHandle(process);
  return 0;
}
