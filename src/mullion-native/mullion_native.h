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
