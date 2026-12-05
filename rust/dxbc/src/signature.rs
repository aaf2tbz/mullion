//! A signature blob: the parameters a shader stage takes or gives, each a semantic name and index bound to a register.
//!
//! ```text
//! 0  number of parameters
//! 4  offset of the first parameter from the start of the blob
//! ```
//!
//! and each parameter, in one of three layouts (`Format`):
//!
//! ```text
//!     stream              u32   V5 and V11_1 only
//!     semantic name       u32   offset of a NUL-terminated string from the start of the blob
//!     semantic index      u32
//!     system value        u32   D3D_NAME
//!     component type      u32   D3D_REGISTER_COMPONENT_TYPE
//!     register            u32
//!     mask                u8
//!     never written       u8    of an output; of an input, always read
//!     (padding)           u16
//!     minimum precision   u32   V11_1 only
//! ```

use crate::u32_at;

/// The layout of a parameter, which the blob's FourCC says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// ISGN, OSGN, PCSG
    V4,
    /// OSG5: a stream before each parameter
    V5,
    /// ISG1, OSG1, PSG1: a stream before and a minimum precision after
    V11_1,
}

impl Format {
    pub const fn parameter_size(self) -> usize {
        match self {
            Format::V4 => 24,
            Format::V5 => 28,
            Format::V11_1 => 32,
        }
    }

    pub const fn from_fourcc(fourcc: u32) -> Option<Self> {
        match &fourcc.to_le_bytes() {
            b"ISGN" | b"OSGN" | b"PCSG" => Some(Format::V4),
            b"OSG5" => Some(Format::V5),
            b"ISG1" | b"OSG1" | b"PSG1" => Some(Format::V11_1),
            _ => None,
        }
    }
}

pub const HEADER_SIZE: usize = 8;
/// D3D11_SO_STREAM_COUNT
pub const STREAMS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// shorter than a header
    TooShort,
    /// the parameters do not fit in the blob
    ParametersOutOfBounds,
    /// a semantic name starts outside the blob or has no NUL before its end
    NameOutOfBounds,
    /// a register lower than the one before it (in its stream)
    RegisterOrder,
    /// a stream lower than the one before it, or not one of the four
    StreamOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parameter<'a> {
    pub stream: u32,
    /// without its NUL
    pub semantic_name: &'a [u8],
    pub semantic_index: u32,
    /// D3D10_SB_NAME, converted from the blob's D3D_NAME (`system_value_to_sb`)
    pub system_value: u32,
    /// D3D10_SB_REGISTER_COMPONENT_TYPE, which has D3D_REGISTER_COMPONENT_TYPE's values
    pub component_type: u32,
    pub register: u32,
    pub mask: u8,
    /// of an output, the components the shader never writes; of an input, those it always reads
    pub never_writes_or_always_reads: u8,
    /// D3D_MIN_PRECISION: the default (0) but in V11_1
    pub min_precision: u32,
}

impl Parameter<'_> {
    pub fn name_char_sum(&self) -> u32 {
        name_char_sum(self.semantic_name)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signature<'a> {
    pub parameters: Vec<Parameter<'a>>,
    /// read by stream: how many of the parameters, in order, are each stream's
    pub stream_parameters: [u32; STREAMS],
    /// read by stream: one past the last stream that has a parameter
    pub streams: u32,
}

/// What a D3D_NAME of a signature is in a shader's own declarations (D3D10_SB_NAME). A tessellation factor is one name
/// with an index in a signature and a name for each in a shader; a pixel shader's outputs (target, depth, coverage)
/// have no name there. Any other value is passed on as it is, as Microsoft's parser does: a DXIL container's go past
/// both lists.
pub fn system_value_to_sb(value: u32, semantic_index: u32) -> u32 {
    match (value, semantic_index) {
        // D3D_NAME_TARGET, _DEPTH, _COVERAGE
        (64..=66, _) => 0,
        // D3D11_NAME_FINAL_QUAD_EDGE_TESSFACTOR: U_EQ_0, V_EQ_0, U_EQ_1, V_EQ_1
        (11, 0..=3) => 11 + semantic_index,
        // _QUAD_INSIDE_: U, V
        (12, 0..=1) => 15 + semantic_index,
        // _TRI_EDGE_: U_EQ_0, V_EQ_0, W_EQ_0
        (13, 0..=2) => 17 + semantic_index,
        // _TRI_INSIDE_
        (14, 0) => 20,
        // _LINE_DETAIL_, which is the second of a line's two factors
        (15, 1) => 21,
        // _LINE_DENSITY_
        (16, 0) => 22,
        _ => value,
    }
}

/// The sum two names are compared by before their characters are: of each character in lower case, as C's `tolower`
/// of a `char` gives it (a byte from 0x80 on counts as negative).
pub fn name_char_sum(name: &[u8]) -> u32 {
    name.iter().fold(0u32, |sum, byte| sum.wrapping_add(byte.to_ascii_lowercase() as i8 as i32 as u32))
}

/// Reads `blob`, the data of a signature blob.
///
/// `by_stream` is how a geometry shader's outputs are read: each parameter keeps its stream, the streams have to
/// come in order, and registers only have to rise within a stream. Otherwise every parameter is stream 0's.
pub fn read(blob: &[u8], format: Format, by_stream: bool) -> Result<Signature<'_>, Error> {
    if blob.len() < HEADER_SIZE {
        return Err(Error::TooShort);
    }
    let count = u32_at(blob, 0).expect("inside the header") as usize;
    let mut signature = Signature::default();
    if count == 0 {
        return Ok(signature);
    }
    let first = u32_at(blob, 4).expect("inside the header") as usize;
    let size = format.parameter_size();
    // a count from the file: checked before anything is reserved for it
    let end = count.checked_mul(size).and_then(|bytes| bytes.checked_add(first));
    if end.is_none_or(|end| end > blob.len()) {
        return Err(Error::ParametersOutOfBounds);
    }
    signature.parameters.reserve_exact(count);
    let has_stream = format != Format::V4;
    let mut stream = 0u32;
    let mut last_register = 0u32;
    for index in 0..count {
        let at = first + index * size;
        let field = |offset: usize| u32_at(blob, at + offset).expect("inside the parameters");
        let own_stream = if has_stream && by_stream { field(0) } else { 0 };
        let at_fields = if has_stream { 4 } else { 0 };
        let field = |offset: usize| field(at_fields + offset);

        let name = blob.get(field(0) as usize..).ok_or(Error::NameOutOfBounds)?;
        let length = name.iter().position(|&byte| byte == 0).ok_or(Error::NameOutOfBounds)?;
        let register = field(16);
        if own_stream != stream {
            if own_stream < stream || own_stream as usize >= STREAMS {
                return Err(Error::StreamOrder);
            }
            stream = own_stream;
        } else if index > 0 && register < last_register {
            return Err(Error::RegisterOrder);
        }
        last_register = register;
        if by_stream {
            signature.stream_parameters[stream as usize] += 1;
            signature.streams = stream + 1;
        }
        let semantic_index = field(4);
        let masks = field(20).to_le_bytes();
        signature.parameters.push(Parameter {
            stream: own_stream,
            semantic_name: &name[..length],
            semantic_index,
            system_value: system_value_to_sb(field(8), semantic_index),
            component_type: field(12),
            register,
            mask: masks[0],
            never_writes_or_always_reads: masks[1],
            min_precision: if format == Format::V11_1 { field(24) } else { 0 },
        });
    }
    Ok(signature)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    pub(crate) struct Raw {
        pub stream: u32,
        pub name: &'static str,
        pub index: u32,
        pub system_value: u32,
        pub component_type: u32,
        pub register: u32,
        pub mask: u8,
        pub rw: u8,
        pub precision: u32,
    }

    pub(crate) fn raw(name: &'static str, index: u32, register: u32) -> Raw {
        Raw { stream: 0, name, index, system_value: 0, component_type: 3, register, mask: 0xf, rw: 0, precision: 0 }
    }

    /// a signature blob as the compiler lays one out: header, parameters, then the names, one copy of each
    pub(crate) fn build(format: Format, parameters: &[Raw]) -> Vec<u8> {
        let mut names: Vec<(&str, u32)> = Vec::new();
        let mut strings = Vec::new();
        let base = HEADER_SIZE + format.parameter_size() * parameters.len();
        let mut blob = Vec::new();
        blob.extend_from_slice(&(parameters.len() as u32).to_le_bytes());
        blob.extend_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
        for parameter in parameters {
            let offset = match names.iter().find(|(name, _)| *name == parameter.name) {
                Some((_, offset)) => *offset,
                None => {
                    let offset = (base + strings.len()) as u32;
                    strings.extend_from_slice(parameter.name.as_bytes());
                    strings.push(0);
                    names.push((parameter.name, offset));
                    offset
                }
            };
            if format != Format::V4 {
                blob.extend_from_slice(&parameter.stream.to_le_bytes());
            }
            for value in [offset, parameter.index, parameter.system_value, parameter.component_type, parameter.register]
            {
                blob.extend_from_slice(&value.to_le_bytes());
            }
            blob.extend_from_slice(&[parameter.mask, parameter.rw, 0, 0]);
            if format == Format::V11_1 {
                blob.extend_from_slice(&parameter.precision.to_le_bytes());
            }
        }
        blob.extend_from_slice(&strings);
        while blob.len() % 4 != 0 {
            blob.push(0xab);
        }
        blob
    }

    #[test]
    fn reads_each_layout() {
        let parameters = [
            Raw { system_value: 1, mask: 0xf, rw: 0x0, ..raw("SV_Position", 0, 0) },
            Raw { mask: 0x3, rw: 0xc, precision: 2, ..raw("TEXCOORD", 0, 1) },
            Raw { mask: 0x7, component_type: 1, ..raw("TEXCOORD", 1, 2) },
        ];
        for format in [Format::V4, Format::V5, Format::V11_1] {
            let blob = build(format, &parameters);
            let signature = read(&blob, format, false).unwrap();
            assert_eq!(signature.parameters.len(), 3);
            assert_eq!((signature.streams, signature.stream_parameters), (0, [0; 4]));
            for (read, wrote) in signature.parameters.iter().zip(&parameters) {
                assert_eq!(read.semantic_name, wrote.name.as_bytes());
                assert_eq!(read.stream, 0);
                assert_eq!(
                    (read.semantic_index, read.system_value, read.component_type, read.register),
                    (wrote.index, wrote.system_value, wrote.component_type, wrote.register)
                );
                assert_eq!((read.mask, read.never_writes_or_always_reads), (wrote.mask, wrote.rw));
                assert_eq!(read.min_precision, if format == Format::V11_1 { wrote.precision } else { 0 });
            }
        }
    }

    #[test]
    fn an_empty_signature_is_one() {
        for bytes in [[0u8; 8], [0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]] {
            assert_eq!(read(&bytes, Format::V4, false).unwrap(), Signature::default());
            assert_eq!(read(&bytes, Format::V11_1, true).unwrap(), Signature::default());
        }
        assert_eq!(read(&[0; 7], Format::V4, false).unwrap_err(), Error::TooShort);
    }

    #[test]
    fn system_values_become_the_shader_s() {
        let converted = |value, index| {
            let blob = build(Format::V4, &[Raw { system_value: value, ..raw("X", index, 0) }]);
            read(&blob, Format::V4, false).unwrap().parameters[0].system_value
        };
        for value in 0..=10 {
            assert_eq!(converted(value, 3), value);
        }
        assert_eq!([converted(64, 0), converted(65, 0), converted(66, 1)], [0, 0, 0]);
        assert_eq!([converted(11, 0), converted(11, 1), converted(11, 2), converted(11, 3)], [11, 12, 13, 14]);
        assert_eq!([converted(12, 0), converted(12, 1)], [15, 16]);
        assert_eq!([converted(13, 0), converted(13, 1), converted(13, 2)], [17, 18, 19]);
        assert_eq!([converted(14, 0), converted(15, 1), converted(16, 0)], [20, 21, 22]);
        // what has no name of its own is passed on
        assert_eq!([converted(11, 4), converted(15, 0), converted(67, 0), converted(1000, 0)], [11, 15, 67, 1000]);
    }

    #[test]
    fn streams_are_counted_and_keep_their_own_register_order() {
        let parameters = [
            Raw { stream: 0, ..raw("A", 0, 0) },
            Raw { stream: 0, ..raw("B", 0, 3) },
            Raw { stream: 2, ..raw("C", 0, 1) },
            Raw { stream: 2, ..raw("D", 0, 1) },
            Raw { stream: 3, ..raw("E", 0, 0) },
        ];
        for format in [Format::V5, Format::V11_1] {
            let blob = build(format, &parameters);
            let signature = read(&blob, format, true).unwrap();
            assert_eq!(signature.stream_parameters, [2, 0, 2, 1]);
            assert_eq!(signature.streams, 4);
            assert_eq!(signature.parameters.iter().map(|p| p.stream).collect::<Vec<_>>(), [0, 0, 2, 2, 3]);
            // as one signature the same registers are out of order
            assert_eq!(read(&blob, format, false).unwrap_err(), Error::RegisterOrder);
        }
        // a format without streams read by stream is all stream 0
        let blob = build(Format::V4, &[raw("A", 0, 0), raw("B", 0, 1)]);
        let signature = read(&blob, Format::V4, true).unwrap();
        assert_eq!((signature.streams, signature.stream_parameters), (1, [2, 0, 0, 0]));
    }

    #[test]
    fn refuses_streams_and_registers_out_of_order() {
        let blob = build(Format::V4, &[raw("A", 0, 1), raw("B", 0, 0)]);
        assert_eq!(read(&blob, Format::V4, false).unwrap_err(), Error::RegisterOrder);
        let blob = build(Format::V5, &[Raw { stream: 1, ..raw("A", 0, 0) }, Raw { stream: 0, ..raw("B", 0, 0) }]);
        assert_eq!(read(&blob, Format::V5, true).unwrap_err(), Error::StreamOrder);
        let blob = build(Format::V5, &[Raw { stream: 4, ..raw("A", 0, 0) }]);
        assert_eq!(read(&blob, Format::V5, true).unwrap_err(), Error::StreamOrder);
        let blob = build(Format::V5, &[Raw { stream: 1, ..raw("A", 0, 2) }, Raw { stream: 1, ..raw("B", 0, 1) }]);
        assert_eq!(read(&blob, Format::V5, true).unwrap_err(), Error::RegisterOrder);
    }

    #[test]
    fn refuses_what_is_outside_the_blob() {
        let good = build(Format::V4, &[raw("POSITION", 0, 0), raw("NORMAL", 0, 1)]);
        let set = |at: usize, value: u32| {
            let mut bytes = good.clone();
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            bytes
        };
        // more parameters than the blob holds, and counts whose size wraps
        for count in [3, 1000, u32::MAX / 24 + 1, u32::MAX] {
            assert_eq!(read(&set(0, count), Format::V4, false).unwrap_err(), Error::ParametersOutOfBounds);
        }
        // parameters that start where they do not fit
        for first in [good.len() as u32 - 40, good.len() as u32, u32::MAX] {
            assert_eq!(read(&set(4, first), Format::V4, false).unwrap_err(), Error::ParametersOutOfBounds);
        }
        // a name that starts outside
        for name in [good.len() as u32 + 1, u32::MAX] {
            assert_eq!(read(&set(8, name), Format::V4, false).unwrap_err(), Error::NameOutOfBounds);
        }
        // and one that does not end inside: the last name's NUL and the padding after it taken away
        let end = good.iter().rposition(|&byte| byte == 0).unwrap();
        assert_eq!(read(&good[..end], Format::V4, false).unwrap_err(), Error::NameOutOfBounds);
        // an empty name at the very end is a name
        assert_eq!(read(&set(8, end as u32), Format::V4, false).unwrap().parameters[0].semantic_name, b"");
    }

    #[test]
    fn name_sums_ignore_case_as_c_does() {
        assert_eq!(name_char_sum(b"TEXCOORD"), name_char_sum(b"texcoord"));
        assert_eq!(name_char_sum(b"ab"), 97 + 98);
        assert_ne!(name_char_sum(b"TEXCOORD"), name_char_sum(b"TEXCOORE"));
        assert_eq!(name_char_sum(&[0x80]), 0x80u8 as i8 as i32 as u32);
    }

    #[test]
    fn a_format_is_known_by_the_blob_s_name() {
        use crate::container::fourcc;
        assert_eq!(Format::from_fourcc(fourcc(b"ISGN")), Some(Format::V4));
        assert_eq!(Format::from_fourcc(fourcc(b"OSG5")), Some(Format::V5));
        assert_eq!(Format::from_fourcc(fourcc(b"PSG1")), Some(Format::V11_1));
        assert_eq!(Format::from_fourcc(fourcc(b"SHEX")), None);
    }
}
