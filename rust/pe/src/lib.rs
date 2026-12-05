//! The Windows side's Rust as one static library, linked into winemetal.dll and reached through the C functions
//! winemetal.dll exports for it (rust/include/mullion_pe.h). Every Windows module links winemetal.dll, so the
//! process has one copy of Rust's standard library.

pub use mullion_dxbc;

pub mod arena;
pub mod log;
pub mod pool;
pub mod selftest;
