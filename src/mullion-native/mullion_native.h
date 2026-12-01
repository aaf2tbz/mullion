/*
 * mullion-native embedder API.
 *
 *  - dxmt_event_*: kqueue-backed Win32-style events whose dup_fd() view is
 *    a pipe fd that survives SCM_RIGHTS (see
 *    src/winemetal/unix/mullion_native_event.c).
 *  - mullion_shared_texture_handle: the POD that
 *    IDXGIResource::GetSharedHandle returns a pointer to and
 *    ID3D11Device::OpenSharedResource accepts (see
 *    src/d3d11/d3d11_texture_shared_native.cpp).
 */

#ifndef MULLION_NATIVE_H
#define MULLION_NATIVE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* == Win32-style events ==================================================== */

#define MULLION_WAIT_INFINITE UINT64_MAX

typedef enum mullion_wait_status {
    MULLION_WAIT_SIGNALED = 0,
    MULLION_WAIT_TIMEOUT  = 1,
    MULLION_WAIT_FAILED   = -1, /* not an event handle */
} mullion_wait_status;

/* Create a Win32-style event. Returns an opaque handle to pass wherever the
 * D3D API takes an event HANDLE (ID3D11Fence::SetEventOnCompletion). */
void* dxmt_event_create(int manual_reset, int initial_state);
void  dxmt_event_signal(void* handle);
void  dxmt_event_clear(void* handle);
void  dxmt_event_close(void* handle);
/* A NEW poll(2)-able fd mirroring the event's signaled state; survives
 * SCM_RIGHTS to another process. Caller closes it. */
int   dxmt_event_dup_fd(void* handle);
mullion_wait_status dxmt_event_wait(void* handle, uint64_t timeout_ns);

/* == D3D12 heaps over shared memory ======================================== */

/* An ID3D12Heap (AddRef'd, queried for `iid`, a const GUID *) whose placed
 * buffers alias the bytes [offset, offset + size) of the shared memory object
 * `fd` (borrowed; the heap maps it and keeps the mapping), so writes through
 * the memory object are what the GPU reads, with no copy.  `device` is an
 * ID3D12Device Mullion made.  `offset` and `size` are in whole pages.
 * heap_type and heap_flags are the application's D3D12_HEAP_TYPE and
 * D3D12_HEAP_FLAGS, advisory.  Returns an HRESULT.  Present only when the
 * image has D3D12. */
int32_t dxmt_open_existing_heap_from_fd(void* device, int fd, uint64_t offset, uint64_t size,
                                        uint32_t heap_type, uint32_t heap_flags, const void* iid,
                                        void** heap);

/* == An embedder's swap chain ============================================== */

/* An embedder that presents by itself makes its back buffers with
 * ID3D11Device::CreateTexture2D.  Setting any private data under this GUID
 * on such a texture (ID3D11DeviceChild::SetPrivateData, before its views
 * are made) names it a swap chain's back buffer: its shader resource and
 * render target views may then take any format of its type group, as a
 * swap chain's buffers do (an sRGB view of R8G8B8A8_UNORM).  Setting no
 * data takes the name away.  {5C1D8E0A-3B7F-4E52-9A41-7E2D6C0BF318} */
#define MULLION_PDID_BACK_BUFFER_INIT \
    { 0x5c1d8e0a, 0x3b7f, 0x4e52, { 0x9a, 0x41, 0x7e, 0x2d, 0x6c, 0x0b, 0xf3, 0x18 } }

/* == Cross-process shared textures ========================================= */

#define MULLION_SHARED_TEXTURE_MAGIC 0x58544D44u /* 'DMTX' */
#define MULLION_SHARED_HANDLE_VERSION 2u

typedef struct mullion_shared_texture_handle {
    uint32_t magic;         /* MULLION_SHARED_TEXTURE_MAGIC */
    uint32_t version;       /* MULLION_SHARED_HANDLE_VERSION */
    int32_t  fd;            /* process-local; send via SCM_RIGHTS, then patch */
    uint32_t width, height;
    uint32_t dxgi_format;   /* DXGI_FORMAT */
    uint32_t mip_levels, array_size, sample_count;
    uint32_t bind_flags, misc_flags, cpu_access;
    uint64_t stride;        /* bytesPerRow, byte-exact for the consumer */
    uint64_t size;          /* logical stride*height (NOT page-padded) */
    uint64_t offset;        /* byte offset of the surface within `fd`; 0 for
                               a surface that owns its whole object, nonzero
                               for a surface placed in a shared heap (one
                               object backs the heap). Not necessarily
                               page-aligned. */
} mullion_shared_texture_handle;

#ifdef __cplusplus
}
#endif

#endif /* MULLION_NATIVE_H */
