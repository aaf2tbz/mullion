/*
 * Native (non-Wine) cross-process shared textures over anonymous POSIX shm.
 *
 * On Windows/Wine shared textures ride D3DKMT + mach-port shared IOSurfaces;
 * neither exists in a native macOS build.  Here a shared texture is instead
 * one linear plane of anonymous shared memory: the shared handle (D3D11's
 * IDXGIResource::GetSharedHandle, D3D12's ID3D12Device::CreateSharedHandle)
 * is a pointer to the POD below, whose fd travels to the peer process via
 * SCM_RIGHTS.  A peer may mmap the fd directly, so the texture's pixels MUST
 * live in the shm at the recorded stride: a linear MTLTexture over a
 * newBufferWithBytesNoCopy buffer wrapping the mapping.
 */

#pragma once

#ifndef _WIN32

#include "../mullion-native/mullion_native.h"
#include "d3d11_3.h"
#include "mullion_texture.hpp"

namespace mullion {

/* The shared handles' wire format is the embedder handle type; alias it so the internal code has one source of
 * truth. */
using shm_texture_pod = mullion_shared_texture_handle;

static_assert(sizeof(shm_texture_pod) == 72, "wire format");

/* A linear 2D texture over shm, described as Direct3D 11 describes it (D3D12 converts): a new anonymous object when
 * import_fd is -1, else the producer's object at its stride, size and offset (the fd is borrowed; the POD gets a dup). */
HRESULT AllocateShmLinearTexture2D(
    WMT::Device device, const D3D11_TEXTURE2D_DESC1 &finalDesc, const WMTTextureInfo &info, int import_fd,
    uint64_t import_stride, uint64_t import_size, uint64_t import_offset, Rc<Texture> &out_texture,
    Rc<TextureAllocation> &out_allocation, shm_texture_pod &out_pod
);

} // namespace mullion

#endif /* !_WIN32 */
