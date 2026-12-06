//! What a shader arrives in: the DXBC container (`container`) and the signatures in it (`signature`). The bytes are
//! the application's, so nothing here trusts a size or an offset it has not checked against the slice it reads.
//!
//! C and C++ reach it through `capi` (rust/include/mullion_dxbc.h); libs/DXBCParser's classes are over it.

pub mod capi;
pub mod container;
pub mod format;
pub mod signature;
pub mod tokens;

/// a little-endian u32 at `at`, if the bytes have one
pub(crate) fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}
