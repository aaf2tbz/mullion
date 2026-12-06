//! A shader's program (the SHDR or SHEX blob): 32-bit tokens, the first its type and version, the second how many
//! tokens it is, then instructions. An instruction's first token has its opcode and its length in tokens; operands
//! follow, each a token and what that token says comes after it (a modifier, immediate values, register indices,
//! and for a register index that is read from another register, that register as an operand of its own).
//!
//! `Program::decode` reads one instruction into the form Microsoft's parser gave the converter (CInstruction and
//! COperand, libs/DXBCParser/ShaderBinary.h), field for field, so the converter's reading of an instruction did not
//! change with its decoder. What differs is what happens to tokens that say something untrue of themselves: a read is
//! never outside the program, where that parser took every length and count from the tokens as it found them.

use crate::format::*;
use crate::u32_at;

/// How deep a register index may be read from a register whose own index is read from a register. The compiler writes
/// one level (`cb0[r1.x + 3]`); a program that nests without end has the parser call itself until the stack is gone.
pub const MAX_INDEX_NESTING: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// fewer than the two tokens every program starts with, or bytes that are not whole tokens
    TooShort,
    /// the length in the program's second token is under two tokens or past the bytes given
    ProgramLength,
    /// no instruction starts there: at or past the program's end
    Offset,
    /// a token an instruction or operand asks for is past the program's end
    PastEnd,
    /// an opcode the format does not have
    Opcode,
    /// a length of zero, or one that ends past the program
    InstructionLength,
    /// a four-component operand whose selection mode is none of the three
    ComponentSelection,
    /// register indices read from registers, nested past `MAX_INDEX_NESTING`
    IndexNesting,
    /// a table (an interface's or a function table's) that does not fit in the program
    Table,
}

/// COperandIndex: one of an operand's register indices.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OperandIndex {
    /// the immediate index: one token, or the two of a 64-bit one
    pub reg_index: [u32; 2],
    /// of an index read from a register (relative): that register's operand type. of an immediate one, the
    /// immediate's operand type
    pub rel_reg_type: u32,
    /// and the component of it that is read
    pub component_name: u32,
    /// and how many indices it has itself
    pub index_dimension: u32,
    pub min_precision: u32,
    /// and its first and second index
    pub rel_index: u32,
    pub rel_index1: u32,
}

/// COperandBase.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Operand {
    pub operand_type: u32,
    pub num_components: u32,
    pub component_selection: u32,
    pub extended: u32,
    pub modifier: u32,
    pub min_precision: u32,
    pub nonuniform: u32,
    pub extended_type: u32,
    /// the write mask's four bytes (it is a u32 in the low one), or the four components of a swizzle
    pub mask_or_swizzle: [u8; 4],
    pub component_name: u32,
    /// an immediate's tokens
    pub value: [u32; 4],
    pub index_type: [u32; 3],
    pub index_dimension: u32,
    pub index: [OperandIndex; 3],
}

/// What CInstruction has of an instruction. `args` is what the opcode declares or says beside its operands, in the
/// order of the fields of that opcode's structure in ShaderBinary.h (rust/include/mullion_dxbc.h lists them).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    pub opcode: u32,
    /// in tokens: the next instruction starts this far after this one's start
    pub length: u32,
    pub num_operands: u32,
    pub extended_opcode_count: u32,
    pub precise_mask: u32,
    /// not 0 when the result is saturated (the token's bit as it is)
    pub saturate: u32,
    pub opcode_ex: [u32; 3],
    pub texel_offset: [i8; 3],
    pub resource_dim_ex: u32,
    pub resource_dim_structure_stride_ex: u32,
    pub resource_return_type_ex: [u32; 4],
    pub args: [u32; 8],
    /// custom data, a function table's functions or an interface's tables: where in the program, in tokens from its
    /// start, and how many tokens. inside the program.
    pub data_offset: u32,
    pub data_tokens: u32,
    pub operands: [Operand; MAX_INSTRUCTION_OPERANDS as usize],
}

/// A program whose length has been checked against the bytes it came in.
#[derive(Debug, Clone, Copy)]
pub struct Program<'a> {
    /// the program's tokens and nothing after them
    bytes: &'a [u8],
}

impl<'a> Program<'a> {
    /// `bytes` is the blob: the program may end before it does, never after.
    pub fn read(bytes: &'a [u8]) -> Result<Self, Error> {
        let length = u32_at(bytes, 4).ok_or(Error::TooShort)? as usize;
        let bytes = length.checked_mul(4).and_then(|size| bytes.get(..size)).ok_or(Error::ProgramLength)?;
        if length < 2 {
            return Err(Error::ProgramLength);
        }
        Ok(Self { bytes })
    }

    /// in tokens
    pub fn len(&self) -> usize {
        self.bytes.len() / 4
    }

    pub fn is_empty(&self) -> bool {
        self.len() <= 2
    }

    fn token(&self, at: usize) -> Result<u32, Error> {
        at.checked_mul(4).and_then(|at| u32_at(self.bytes, at)).ok_or(Error::PastEnd)
    }

    fn version(&self) -> u32 {
        self.token(0).expect("a program has two tokens")
    }

    /// D3D10_SB_TOKENIZED_PROGRAM_TYPE
    pub fn program_type(&self) -> u32 {
        PROGRAM_TYPE.of(self.version())
    }

    pub fn major_version(&self) -> u32 {
        PROGRAM_MAJOR_VERSION.of(self.version())
    }

    pub fn minor_version(&self) -> u32 {
        PROGRAM_MINOR_VERSION.of(self.version())
    }

    /// The instruction that starts `offset` tokens into the program (the first at 2). The next starts at
    /// `offset + length`, which is inside the program or its end.
    pub fn decode(&self, offset: usize) -> Result<Instruction, Error> {
        if offset < 2 || offset >= self.len() {
            return Err(Error::Offset);
        }
        let mut cursor = Cursor { program: self, at: offset };
        let token = cursor.next()?;
        let opcode = OPCODE_TYPE.of(token);
        if opcode >= NUM_OPCODES {
            return Err(Error::Opcode);
        }
        let mut instruction = Instruction {
            opcode,
            length: INSTRUCTION_LENGTH.of(token),
            num_operands: OPERAND_COUNTS[opcode as usize] as u32,
            precise_mask: INSTRUCTION_PRECISE_VALUES.of(token),
            saturate: INSTRUCTION_SATURATE.of(token),
            ..Default::default()
        };
        // shader model 5.1 gave declarations a register space
        let model_5_1 = self.major_version() > 5 || (self.major_version() == 5 && self.minor_version() > 0);
        let space = |cursor: &mut Cursor| if model_5_1 { cursor.next() } else { Ok(0) };

        let mut extended = OPCODE_EXTENDED.of(token) != 0;
        if extended && (opcode == OPCODE_DCL_INTERFACE || opcode == OPCODE_DCL_FUNCTION_TABLE) {
            // these may be longer than the first token's length can say: the next token is the length
            instruction.extended_opcode_count = 1;
            instruction.length = cursor.next()?;
        } else {
            for index in 0..MAX_SIMULTANEOUS_EXTENDED_OPCODES as usize {
                if !extended {
                    break;
                }
                instruction.extended_opcode_count += 1;
                let token = cursor.next()?;
                extended = OPCODE_EXTENDED.of(token) != 0;
                instruction.opcode_ex[index] = EXTENDED_OPCODE_TYPE.of(token);
                match instruction.opcode_ex[index] {
                    EXTENDED_OPCODE_SAMPLE_CONTROLS => {
                        for (offset, field) in instruction.texel_offset.iter_mut().zip(ADDRESS_OFFSET) {
                            // four bits, two's complement
                            let bits = field.of(token) as u8;
                            *offset = (if bits & 8 != 0 { bits | 0xf0 } else { bits }) as i8;
                        }
                    }
                    EXTENDED_OPCODE_RESOURCE_DIM => {
                        instruction.resource_dim_ex = EXTENDED_RESOURCE_DIMENSION.of(token);
                        instruction.resource_dim_structure_stride_ex =
                            EXTENDED_RESOURCE_DIMENSION_STRUCTURE_STRIDE.of(token);
                    }
                    EXTENDED_OPCODE_RESOURCE_RETURN_TYPE => {
                        instruction.resource_return_type_ex =
                            EXTENDED_RESOURCE_RETURN_TYPE.map(|field| field.of(token));
                    }
                    _ => {}
                }
            }
        }

        let args = &mut instruction.args;
        let operands = &mut instruction.operands;
        match opcode {
            OPCODE_CUSTOMDATA => {
                instruction.precise_mask = 0;
                instruction.saturate = 0;
                instruction.num_operands = 0;
                args[0] = CUSTOMDATA_CLASS.of(token);
                // its length is its second token: the opcode token and that one, then the data
                let length = cursor.peek()?;
                instruction.length = length.max(2);
                if length > 2 {
                    instruction.data_offset = cursor.at as u32 + 1;
                    instruction.data_tokens = length - 2;
                }
            }
            OPCODE_DCL_FUNCTION_BODY => args[0] = cursor.next()?,
            OPCODE_DCL_FUNCTION_TABLE => {
                args[0] = cursor.next()?;
                args[1] = cursor.next()?;
                (instruction.data_offset, instruction.data_tokens) =
                    cursor.table(args[1], offset, instruction.length)?;
            }
            OPCODE_DCL_INTERFACE => {
                args[0] = INTERFACE_INDEXED_BIT.of(token);
                args[1] = cursor.next()? & 0xffff;
                args[2] = cursor.next()?;
                let lengths = cursor.next()?;
                args[3] = INTERFACE_TABLE_LENGTH.of(lengths);
                args[4] = INTERFACE_ARRAY_LENGTH.of(lengths);
                (instruction.data_offset, instruction.data_tokens) =
                    cursor.table(args[3], offset, instruction.length)?;
            }
            OPCODE_INTERFACE_CALL => {
                args[0] = cursor.next()?;
                operands[0] = cursor.operand(0)?;
            }
            OPCODE_DCL_RESOURCE => {
                args[0] = RESOURCE_DIMENSION.of(token);
                operands[0] = cursor.operand(0)?;
                let types = cursor.next()?;
                for (arg, field) in args[1..5].iter_mut().zip(RESOURCE_RETURN_TYPE) {
                    *arg = field.of(types);
                }
                args[5] = RESOURCE_SAMPLE_COUNT.of(token);
                args[6] = space(&mut cursor)?;
            }
            OPCODE_DCL_SAMPLER => {
                args[0] = SAMPLER_MODE.of(token);
                operands[0] = cursor.operand(0)?;
                args[1] = space(&mut cursor)?;
            }
            OPCODE_DCL_STREAM | OPCODE_DCL_INPUT | OPCODE_DCL_OUTPUT => operands[0] = cursor.operand(0)?,
            OPCODE_DCL_TEMPS | OPCODE_DCL_MAX_OUTPUT_VERTEX_COUNT | OPCODE_DCL_GS_INSTANCE_COUNT => {
                args[0] = cursor.next()?
            }
            // a float's bits, and two counts
            OPCODE_DCL_HS_MAX_TESSFACTOR
            | OPCODE_DCL_HS_FORK_PHASE_INSTANCE_COUNT
            | OPCODE_DCL_HS_JOIN_PHASE_INSTANCE_COUNT => args[0] = cursor.next()?,
            OPCODE_DCL_INDEXABLE_TEMP => {
                args[0] = cursor.next()?;
                args[1] = cursor.next()?;
                // how many components, as a mask of the first so many
                args[2] = match cursor.next()?.clamp(1, 4) {
                    1 => OPERAND_4_COMPONENT_MASK_X,
                    2 => OPERAND_4_COMPONENT_MASK_X | OPERAND_4_COMPONENT_MASK_Y,
                    3 => OPERAND_4_COMPONENT_MASK_X | OPERAND_4_COMPONENT_MASK_Y | OPERAND_4_COMPONENT_MASK_Z,
                    _ => OPERAND_4_COMPONENT_MASK_ALL,
                };
            }
            OPCODE_DCL_INPUT_SIV | OPCODE_DCL_INPUT_SGV | OPCODE_DCL_OUTPUT_SIV | OPCODE_DCL_OUTPUT_SGV => {
                operands[0] = cursor.operand(0)?;
                args[0] = NAME.of(cursor.next()?);
            }
            OPCODE_DCL_INPUT_PS => {
                args[0] = INPUT_INTERPOLATION_MODE.of(token);
                operands[0] = cursor.operand(0)?;
            }
            OPCODE_DCL_INPUT_PS_SIV | OPCODE_DCL_INPUT_PS_SGV => {
                args[1] = INPUT_INTERPOLATION_MODE.of(token);
                operands[0] = cursor.operand(0)?;
                args[0] = NAME.of(cursor.next()?);
            }
            OPCODE_DCL_INDEX_RANGE => {
                operands[0] = cursor.operand(0)?;
                args[0] = cursor.next()?;
            }
            OPCODE_DCL_CONSTANT_BUFFER => {
                args[0] = CONSTANT_BUFFER_ACCESS_PATTERN.of(token);
                operands[0] = cursor.operand(0)?;
                if model_5_1 {
                    args[1] = cursor.next()?;
                    args[2] = cursor.next()?;
                } else {
                    // before 5.1 the operand's second index is the size
                    args[1] = operands[0].index[1].reg_index[0];
                }
            }
            OPCODE_DCL_GS_OUTPUT_PRIMITIVE_TOPOLOGY => args[0] = GS_OUTPUT_PRIMITIVE_TOPOLOGY.of(token),
            OPCODE_DCL_GS_INPUT_PRIMITIVE => args[0] = GS_INPUT_PRIMITIVE.of(token),
            OPCODE_DCL_GLOBAL_FLAGS => args[0] = GLOBAL_FLAGS.of(token),
            OPCODE_DCL_INPUT_CONTROL_POINT_COUNT => args[0] = INPUT_CONTROL_POINT_COUNT.of(token),
            OPCODE_DCL_OUTPUT_CONTROL_POINT_COUNT => args[0] = OUTPUT_CONTROL_POINT_COUNT.of(token),
            OPCODE_DCL_TESS_DOMAIN => args[0] = TESS_DOMAIN.of(token),
            OPCODE_DCL_TESS_PARTITIONING => args[0] = TESS_PARTITIONING.of(token),
            OPCODE_DCL_TESS_OUTPUT_PRIMITIVE => args[0] = TESS_OUTPUT_PRIMITIVE.of(token),
            OPCODE_DCL_THREAD_GROUP => {
                for arg in &mut args[..3] {
                    *arg = cursor.next()?;
                }
            }
            OPCODE_DCL_UNORDERED_ACCESS_VIEW_TYPED => {
                args[0] = RESOURCE_DIMENSION.of(token);
                args[5] = RESOURCE_FLAGS.of(token);
                operands[0] = cursor.operand(0)?;
                let types = cursor.next()?;
                for (arg, field) in args[1..5].iter_mut().zip(RESOURCE_RETURN_TYPE) {
                    *arg = field.of(types);
                }
                args[6] = space(&mut cursor)?;
            }
            OPCODE_DCL_UNORDERED_ACCESS_VIEW_RAW => {
                args[0] = RESOURCE_FLAGS.of(token);
                operands[0] = cursor.operand(0)?;
                args[1] = space(&mut cursor)?;
            }
            OPCODE_DCL_UNORDERED_ACCESS_VIEW_STRUCTURED => {
                args[1] = RESOURCE_FLAGS.of(token);
                operands[0] = cursor.operand(0)?;
                args[0] = cursor.next()?;
                args[2] = space(&mut cursor)?;
            }
            OPCODE_DCL_THREAD_GROUP_SHARED_MEMORY_RAW => {
                operands[0] = cursor.operand(0)?;
                args[0] = cursor.next()?;
            }
            OPCODE_DCL_THREAD_GROUP_SHARED_MEMORY_STRUCTURED => {
                operands[0] = cursor.operand(0)?;
                args[0] = cursor.next()?;
                args[1] = cursor.next()?;
            }
            OPCODE_DCL_RESOURCE_RAW => {
                operands[0] = cursor.operand(0)?;
                args[0] = space(&mut cursor)?;
            }
            OPCODE_DCL_RESOURCE_STRUCTURED => {
                operands[0] = cursor.operand(0)?;
                args[0] = cursor.next()?;
                args[1] = space(&mut cursor)?;
            }
            OPCODE_SYNC => args[0] = SYNC_FLAGS.of(token),
            OPCODE_RESINFO => {
                args[0] = RESINFO_RETURN_TYPE.of(token);
                for operand in &mut operands[..3] {
                    *operand = cursor.operand(0)?;
                }
            }
            OPCODE_SAMPLE_INFO => {
                args[0] = INSTRUCTION_RETURN_TYPE.of(token);
                for operand in &mut operands[..2] {
                    *operand = cursor.operand(0)?;
                }
            }
            OPCODE_IF | OPCODE_BREAKC | OPCODE_CONTINUEC | OPCODE_RETC | OPCODE_DISCARD => {
                args[0] = INSTRUCTION_TEST_BOOLEAN.of(token);
                operands[0] = cursor.operand(0)?;
            }
            OPCODE_CALLC => {
                args[0] = INSTRUCTION_TEST_BOOLEAN.of(token);
                for operand in &mut operands[..2] {
                    *operand = cursor.operand(0)?;
                }
            }
            _ => {
                for operand in &mut operands[..instruction.num_operands as usize] {
                    *operand = cursor.operand(0)?;
                }
            }
        }

        // the next instruction is at the length the instruction gave, whatever its operands took
        let end = offset as u64 + instruction.length as u64;
        if instruction.length == 0 || end > self.len() as u64 {
            return Err(Error::InstructionLength);
        }
        // and custom data is in the program wherever tokens that extend its opcode put it
        if instruction.data_offset as u64 + instruction.data_tokens as u64 > self.len() as u64 {
            return Err(Error::Table);
        }
        Ok(instruction)
    }

    /// Every instruction in order, ending after the first that does not decode.
    pub fn instructions(&self) -> impl Iterator<Item = Result<(usize, Instruction), Error>> + '_ {
        let mut offset = 2;
        std::iter::from_fn(move || {
            if offset >= self.len() {
                return None;
            }
            let decoded = self.decode(offset).map(|instruction| (offset, instruction));
            offset = match &decoded {
                Ok((_, instruction)) => offset + instruction.length as usize,
                Err(_) => self.len(),
            };
            Some(decoded)
        })
    }

    /// the tokens an instruction's `data_offset` and `data_tokens` name
    pub fn data(&self, instruction: &Instruction) -> &'a [u8] {
        let start = instruction.data_offset as usize * 4;
        &self.bytes[start..start + instruction.data_tokens as usize * 4]
    }
}

struct Cursor<'a> {
    program: &'a Program<'a>,
    at: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Result<u32, Error> {
        self.program.token(self.at)
    }

    fn next(&mut self) -> Result<u32, Error> {
        let token = self.peek()?;
        self.at += 1;
        Ok(token)
    }

    /// `length` tokens from here on, as an offset and a count, if the program has them and they are what is left of
    /// the instruction, which started at `start` and says it is `instruction` tokens
    fn table(&self, length: u32, start: usize, instruction: u32) -> Result<(u32, u32), Error> {
        if self.at as u64 + length as u64 > self.program.len() as u64 {
            return Err(Error::Table);
        }
        if (self.at - start) as u64 + length as u64 != instruction as u64 {
            return Err(Error::InstructionLength);
        }
        Ok((self.at as u32, length))
    }

    fn operand(&mut self, nesting: u32) -> Result<Operand, Error> {
        let token = self.next()?;
        let mut operand = Operand {
            operand_type: OPERAND_TYPE.of(token),
            num_components: OPERAND_NUM_COMPONENTS.of(token),
            extended: OPERAND_EXTENDED.of(token),
            ..Default::default()
        };
        let immediate = matches!(operand.operand_type, OPERAND_TYPE_IMMEDIATE32 | OPERAND_TYPE_IMMEDIATE64);
        if !immediate {
            if operand.num_components == OPERAND_4_COMPONENT {
                operand.component_selection = OPERAND_4_COMPONENT_SELECTION_MODE.of(token);
                match operand.component_selection {
                    OPERAND_4_COMPONENT_MASK_MODE => {
                        operand.mask_or_swizzle = OPERAND_4_COMPONENT_MASK.of(token).to_le_bytes()
                    }
                    OPERAND_4_COMPONENT_SWIZZLE_MODE => {
                        operand.mask_or_swizzle = OPERAND_4_COMPONENT_SWIZZLE_SOURCE.map(|field| field.of(token) as u8)
                    }
                    OPERAND_4_COMPONENT_SELECT_1_MODE => {
                        operand.component_name = OPERAND_4_COMPONENT_SELECT_1.of(token);
                        operand.mask_or_swizzle = [operand.component_name as u8; 4];
                    }
                    _ => return Err(Error::ComponentSelection),
                }
            }
            operand.index_dimension = OPERAND_INDEX_DIMENSION.of(token);
            for (index_type, field) in operand.index_type.iter_mut().zip(OPERAND_INDEX_REPRESENTATION) {
                *index_type = field.of(token);
            }
            // only as many as the operand has indices
            operand.index_type[operand.index_dimension as usize..].fill(0);
        }
        if operand.extended != 0 {
            let token = self.next()?;
            operand.extended_type = EXTENDED_OPERAND_TYPE.of(token);
            if operand.extended_type == EXTENDED_OPERAND_MODIFIER {
                operand.modifier = OPERAND_MODIFIER.of(token);
                operand.min_precision = OPERAND_MIN_PRECISION.of(token);
                operand.nonuniform = OPERAND_NON_UNIFORM.of(token);
            }
        }
        if immediate {
            let count = match operand.num_components {
                OPERAND_1_COMPONENT => 1,
                OPERAND_4_COMPONENT => 4,
                _ => 0,
            };
            for value in &mut operand.value[..count] {
                *value = self.next()?;
            }
        }
        for dimension in 0..operand.index_dimension as usize {
            operand.index[dimension] = self.index(operand.index_type[dimension], nesting)?;
        }
        Ok(operand)
    }

    fn index(&mut self, representation: u32, nesting: u32) -> Result<OperandIndex, Error> {
        let mut index = OperandIndex::default();
        if matches!(representation, OPERAND_INDEX_IMMEDIATE32 | OPERAND_INDEX_IMMEDIATE32_PLUS_RELATIVE) {
            index.reg_index[0] = self.next()?;
        }
        match representation {
            OPERAND_INDEX_IMMEDIATE32 => {
                index.component_name = COMPONENT_X;
                index.rel_reg_type = OPERAND_TYPE_IMMEDIATE32;
            }
            OPERAND_INDEX_IMMEDIATE64 => {
                index.reg_index = [self.next()?, self.next()?];
                index.component_name = COMPONENT_X;
                index.rel_reg_type = OPERAND_TYPE_IMMEDIATE64;
            }
            // the two that read the index from a register: the field has two bits, and these are its other values
            _ => {
                if nesting >= MAX_INDEX_NESTING {
                    return Err(Error::IndexNesting);
                }
                let register = self.operand(nesting + 1)?;
                index.rel_index = register.index[0].reg_index[0];
                index.rel_index1 = register.index[1].reg_index[0];
                index.rel_reg_type = register.operand_type;
                index.index_dimension = register.index_dimension;
                index.component_name = register.component_name;
                index.min_precision = register.min_precision;
            }
        }
        Ok(index)
    }
}

#[cfg(test)]
mod tests;
