//! The C functions (rust/include/mullion_dxbc.h).

use crate::container::Container;
use crate::signature::{self, Format, STREAMS, Signature};
use crate::tokens::{Instruction, Operand, OperandIndex, Program};
use std::ffi::c_char;
use std::mem::{align_of, size_of};
use std::{ptr, slice};

/// libs/DXBCParser's D3D11_SIGNATURE_PARAMETER, which a block of these is read as
#[repr(C)]
pub struct CParameter {
    pub stream: u32,
    pub semantic_name: *mut c_char,
    pub semantic_index: u32,
    pub system_value: u32,
    pub component_type: u32,
    pub register: u32,
    pub mask: u8,
    pub never_writes_or_always_reads: u8,
    pub min_precision: u32,
}

const _: () = {
    // the C++ struct's, with 64-bit and with 32-bit pointers
    assert!(size_of::<CParameter>() == if size_of::<usize>() == 8 { 40 } else { 32 });
    assert!(align_of::<CParameter>() == size_of::<usize>());
};

const _: () = {
    // mullion_dxbc.h's structures, which have static_asserts of the same sizes
    assert!(size_of::<OperandIndex>() == 32);
    assert!(size_of::<Operand>() == 168);
    assert!(size_of::<Instruction>() == 104 + 8 * 168);
};

/// mullion_dxbc_signature_info
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SignatureInfo {
    pub parameters: u32,
    pub streams: u32,
    pub stream_parameters: [u32; STREAMS],
    pub bytes: usize,
}

pub const OK: i32 = 0;
pub const INVALID: i32 = 1;
pub const TOO_SMALL: i32 = 2;

/// the size of the block a signature is written into: the parameters, a name sum for each, then the names
fn block_size(signature: &Signature) -> usize {
    let names: usize = signature.parameters.iter().map(|parameter| parameter.semantic_name.len() + 1).sum();
    signature.parameters.len() * (size_of::<CParameter>() + size_of::<u32>()) + names
}

/// # Safety
/// `block` is `block_size(signature)` writable bytes.
unsafe fn write_block(signature: &Signature, block: *mut u8) {
    let count = signature.parameters.len();
    // SAFETY: the three parts are inside the block, by block_size()
    unsafe {
        let parameters = block.cast::<CParameter>();
        let sums = block.add(count * size_of::<CParameter>()).cast::<u32>();
        let mut name = sums.add(count).cast::<u8>();
        for (index, parameter) in signature.parameters.iter().enumerate() {
            let length = parameter.semantic_name.len();
            ptr::copy_nonoverlapping(parameter.semantic_name.as_ptr(), name, length);
            name.add(length).write(0);
            // the caller's block is aligned as malloc's is or not at all: nothing here relies on it
            parameters.add(index).write_unaligned(CParameter {
                stream: parameter.stream,
                semantic_name: name.cast(),
                semantic_index: parameter.semantic_index,
                system_value: parameter.system_value,
                component_type: parameter.component_type,
                register: parameter.register,
                mask: parameter.mask,
                never_writes_or_always_reads: parameter.never_writes_or_always_reads,
                min_precision: parameter.min_precision,
            });
            sums.add(index).write_unaligned(parameter.name_char_sum());
            name = name.add(length + 1);
        }
    }
}

/// # Safety
/// `bytes` is `size` readable bytes, or NULL.
unsafe fn bytes_arg<'a>(bytes: *const u8, size: u32) -> Option<&'a [u8]> {
    // SAFETY: the caller's
    (!bytes.is_null()).then(|| unsafe { slice::from_raw_parts(bytes, size as usize) })
}

/// # Safety
/// `container` is `size` readable bytes, or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_dxbc_container_valid(container: *const u8, size: u32) -> i32 {
    // SAFETY: the caller's
    unsafe { bytes_arg(container, size) }.is_some_and(|bytes| Container::read(bytes).is_ok()) as i32
}

/// # Safety
/// `blob` is `size` readable bytes, `block` `block_size` writable bytes or NULL, `info` a mullion_dxbc_signature_info.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_dxbc_read_signature(
    blob: *const u8,
    size: u32,
    format: u32,
    by_stream: u32,
    block: *mut u8,
    block_size_given: usize,
    info: *mut SignatureInfo,
) -> i32 {
    let format = match format {
        0 => Format::V4,
        1 => Format::V5,
        2 => Format::V11_1,
        _ => return INVALID,
    };
    // SAFETY: the caller's
    let Some(blob) = (unsafe { bytes_arg(blob, size) }) else { return INVALID };
    let Ok(signature) = signature::read(blob, format, by_stream != 0) else { return INVALID };
    let bytes = block_size(&signature);
    if !info.is_null() {
        let info_value = SignatureInfo {
            parameters: signature.parameters.len() as u32,
            streams: signature.streams,
            stream_parameters: signature.stream_parameters,
            bytes,
        };
        // SAFETY: the caller's
        unsafe { info.write_unaligned(info_value) };
    }
    if block.is_null() {
        return OK;
    }
    if block_size_given < bytes {
        return TOO_SMALL;
    }
    // SAFETY: the caller's block holds `bytes`
    unsafe { write_block(&signature, block) };
    OK
}

/// How many tokens the program in the `size` bytes of a shader's code blob is, or 0 when they are not a program: the
/// length it gives itself is under its own two tokens or past the blob.
///
/// # Safety
/// `blob` is `size` readable bytes, or NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_dxbc_program_tokens(blob: *const u8, size: u32) -> u32 {
    // SAFETY: the caller's
    unsafe { bytes_arg(blob, size) }
        .and_then(|bytes| Program::read(bytes).ok())
        .map_or(0, |program| program.len() as u32)
}

/// Decodes the instruction `offset` tokens into the program of `tokens` tokens at `program` (a length
/// mullion_dxbc_program_tokens gave) into `instruction`.
///
/// # Safety
/// `program` is `tokens` readable tokens, at any alignment; `instruction` is a mullion_dxbc_instruction.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mullion_dxbc_decode_instruction(
    program: *const u8,
    tokens: u32,
    offset: u32,
    instruction: *mut Instruction,
) -> i32 {
    if program.is_null() || instruction.is_null() {
        return INVALID;
    }
    // SAFETY: the caller's
    let bytes = unsafe { slice::from_raw_parts(program, tokens as usize * 4) };
    // the length is read again: this function takes no one's word for it
    let decoded = Program::read(bytes).and_then(|program| program.decode(offset as usize));
    match decoded {
        Ok(decoded) => {
            // SAFETY: the caller's
            unsafe { instruction.write_unaligned(decoded) };
            OK
        }
        Err(_) => INVALID,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::tests::build as container;
    use crate::signature::tests::{Raw, build, raw};
    use std::ffi::CStr;

    fn read(blob: &[u8], format: u32, by_stream: u32) -> Result<(SignatureInfo, Vec<u64>), i32> {
        let mut info = SignatureInfo::default();
        let size = blob.len() as u32;
        // SAFETY: a slice, no block, an info
        let result = unsafe {
            mullion_dxbc_read_signature(blob.as_ptr(), size, format, by_stream, ptr::null_mut(), 0, &mut info)
        };
        if result != OK {
            return Err(result);
        }
        // u64s, as aligned as malloc's
        let mut block = vec![0u64; info.bytes.div_ceil(8)];
        let mut again = SignatureInfo::default();
        // SAFETY: a block of the size asked for
        let result = unsafe {
            mullion_dxbc_read_signature(
                blob.as_ptr(),
                size,
                format,
                by_stream,
                block.as_mut_ptr().cast(),
                info.bytes,
                &mut again,
            )
        };
        assert_eq!((result, again), (OK, info));
        if info.bytes > 0 {
            // SAFETY: one byte less than it needs
            let result = unsafe {
                mullion_dxbc_read_signature(
                    blob.as_ptr(),
                    size,
                    format,
                    by_stream,
                    block.as_mut_ptr().cast(),
                    info.bytes - 1,
                    ptr::null_mut(),
                )
            };
            assert_eq!(result, TOO_SMALL);
        }
        Ok((info, block))
    }

    #[test]
    fn a_block_is_parameters_sums_and_names() {
        let parameters = [
            Raw { stream: 0, system_value: 1, ..raw("SV_Position", 0, 0) },
            Raw { stream: 1, mask: 3, rw: 12, precision: 2, ..raw("TexCoord", 4, 0) },
            Raw { stream: 1, ..raw("TexCoord", 5, 1) },
        ];
        let blob = build(Format::V11_1, &parameters);
        let (info, block) = read(&blob, 2, 1).unwrap();
        assert_eq!((info.parameters, info.streams, info.stream_parameters), (3, 2, [1, 2, 0, 0]));
        assert_eq!(info.bytes, 3 * (size_of::<CParameter>() + 4) + 12 + 9 + 9);
        // SAFETY: what the block was filled with
        unsafe {
            let read = slice::from_raw_parts(block.as_ptr().cast::<CParameter>(), 3);
            let sums = slice::from_raw_parts(block.as_ptr().cast::<CParameter>().add(3).cast::<u32>(), 3);
            for ((read, wrote), sum) in read.iter().zip(&parameters).zip(sums) {
                let name = CStr::from_ptr(read.semantic_name);
                assert_eq!(name.to_bytes(), wrote.name.as_bytes());
                let inside = block.as_ptr_range();
                let name = name.to_bytes_with_nul().as_ptr_range();
                assert!(inside.start.cast() <= name.start && name.end <= inside.end.cast());
                assert_eq!(*sum, signature::name_char_sum(wrote.name.as_bytes()));
                assert_eq!(
                    (read.stream, read.semantic_index, read.register),
                    (wrote.stream, wrote.index, wrote.register)
                );
                assert_eq!((read.system_value, read.component_type), (wrote.system_value, wrote.component_type));
                assert_eq!(
                    (read.mask, read.never_writes_or_always_reads, read.min_precision),
                    (wrote.mask, wrote.rw, wrote.precision)
                );
            }
        }
    }

    #[test]
    fn nothing_is_a_signature_of_no_bytes() {
        let (info, _) = read(&[0; 8], 0, 0).unwrap();
        assert_eq!(info, SignatureInfo::default());
    }

    #[test]
    fn says_what_is_not_valid() {
        let blob = build(Format::V4, &[raw("A", 0, 1), raw("B", 0, 0)]);
        assert_eq!(read(&blob, 0, 0).unwrap_err(), INVALID);
        assert_eq!(read(&blob, 3, 0).unwrap_err(), INVALID);
        // SAFETY: no blob at all
        assert_eq!(
            unsafe { mullion_dxbc_read_signature(ptr::null(), 8, 0, 0, ptr::null_mut(), 0, ptr::null_mut()) },
            INVALID
        );
        let bytes = container(&[(b"ISGN", &blob)]);
        // SAFETY: slices, and no container at all
        unsafe {
            assert_eq!(mullion_dxbc_container_valid(bytes.as_ptr(), bytes.len() as u32), 1);
            assert_eq!(mullion_dxbc_container_valid(bytes.as_ptr(), bytes.len() as u32 - 1), 0);
            assert_eq!(mullion_dxbc_container_valid(ptr::null(), 32), 0);
        }
    }
}
