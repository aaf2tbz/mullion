/* Direct3D 11's native shared textures: see mullion_shm_texture.hpp. */

#pragma once

#ifndef _WIN32

#include "d3d11_device.hpp"
#include "mullion_shm_texture.hpp"

namespace mullion {

inline HRESULT
AllocateShmLinearTexture2D(
    MTLD3D11Device *pDevice, const D3D11_TEXTURE2D_DESC1 &finalDesc, const WMTTextureInfo &info, int import_fd,
    uint64_t import_stride, uint64_t import_size, uint64_t import_offset, Rc<Texture> &out_texture,
    Rc<TextureAllocation> &out_allocation, shm_texture_pod &out_pod
) {
  return AllocateShmLinearTexture2D(
      pDevice->GetMTLDevice(), finalDesc, info, import_fd, import_stride, import_size, import_offset, out_texture,
      out_allocation, out_pod
  );
}

} // namespace mullion

#endif /* !_WIN32 */
