// a field that is 0 is still written where it is in its token
#![allow(clippy::identity_op)]

use super::*;

const TEMP: u32 = 0;
const CONSTANT_BUFFER: u32 = 8;

/// a program of these tokens after its two: a pixel shader of the version given
fn program(major: u32, minor: u32, tokens: &[u32]) -> Vec<u8> {
    let mut all = vec![major << 4 | minor, tokens.len() as u32 + 2];
    all.extend_from_slice(tokens);
    all.iter().flat_map(|token| token.to_le_bytes()).collect()
}

fn opcode(opcode: u32, length: u32) -> u32 {
    opcode | length << 24
}

/// `r<n>` with a write mask, as a destination is written
fn temp_masked(mask: u32) -> u32 {
    TEMP << 12 | OPERAND_4_COMPONENT | OPERAND_4_COMPONENT_MASK_MODE << 2 | mask << 4 | 1 << 20
}

/// `r<n>.<component>`
fn temp_select(component: u32) -> u32 {
    TEMP << 12 | OPERAND_4_COMPONENT | OPERAND_4_COMPONENT_SELECT_1_MODE << 2 | component << 4 | 1 << 20
}

const IMMEDIATE_VEC4: u32 = OPERAND_TYPE_IMMEDIATE32 << 12 | OPERAND_4_COMPONENT;

fn decode_all(bytes: &[u8]) -> Result<Vec<Instruction>, Error> {
    Program::read(bytes)?.instructions().map(|decoded| decoded.map(|(_, instruction)| instruction)).collect()
}

#[test]
fn reads_a_program_s_instructions() {
    let bytes = program(
        5,
        0,
        &[
            opcode(OPCODE_DCL_TEMPS, 2),
            3,
            // mov r2.xyz, l(1, 2, 3, 4)
            opcode(OPCODE_MOV, 8),
            temp_masked(0x7),
            2,
            IMMEDIATE_VEC4,
            1,
            2,
            3,
            4,
            opcode(OPCODE_RET, 1),
        ],
    );
    let program = Program::read(&bytes).unwrap();
    assert_eq!((program.len(), program.major_version(), program.minor_version()), (13, 5, 0));
    let decoded: Vec<_> = program.instructions().map(Result::unwrap).collect();
    assert_eq!(decoded.iter().map(|(offset, _)| *offset).collect::<Vec<_>>(), [2, 4, 12]);

    let temps = &decoded[0].1;
    assert_eq!((temps.opcode, temps.length, temps.args[0]), (OPCODE_DCL_TEMPS, 2, 3));

    let mov = &decoded[1].1;
    assert_eq!((mov.opcode, mov.length, mov.num_operands), (OPCODE_MOV, 8, 2));
    let to = &mov.operands[0];
    assert_eq!((to.operand_type, to.num_components, to.index_dimension), (TEMP, OPERAND_4_COMPONENT, 1));
    assert_eq!(to.component_selection, OPERAND_4_COMPONENT_MASK_MODE);
    assert_eq!(u32::from_le_bytes(to.mask_or_swizzle), 0x70);
    assert_eq!((to.index_type[0], to.index[0].reg_index[0]), (OPERAND_INDEX_IMMEDIATE32, 2));
    assert_eq!((to.index[0].rel_reg_type, to.index[0].component_name), (OPERAND_TYPE_IMMEDIATE32, COMPONENT_X));
    let from = &mov.operands[1];
    assert_eq!((from.operand_type, from.index_dimension, from.value), (OPERAND_TYPE_IMMEDIATE32, 0, [1, 2, 3, 4]));
    assert_eq!(mov.operands[2], Operand::default());

    assert_eq!((decoded[2].1.opcode, decoded[2].1.num_operands), (OPCODE_RET, 0));
}

#[test]
fn reads_an_index_that_is_read_from_a_register() {
    // mov r0.x, cb1[r3.y + 7].zwxy with a negated source
    let swizzle = 2 | 3 << 2 | 0 << 4 | 1 << 6;
    let constant_buffer = CONSTANT_BUFFER << 12
        | OPERAND_4_COMPONENT
        | OPERAND_4_COMPONENT_SWIZZLE_MODE << 2
        | swizzle << 4
        | 2 << 20
        | OPERAND_INDEX_IMMEDIATE32 << 22
        | OPERAND_INDEX_IMMEDIATE32_PLUS_RELATIVE << 25
        | 1 << 31;
    let negate = EXTENDED_OPERAND_MODIFIER | 1 << 6;
    let bytes =
        program(5, 0, &[opcode(OPCODE_MOV, 9), temp_masked(0x1), 0, constant_buffer, negate, 1, 7, temp_select(1), 3]);
    let mov = &decode_all(&bytes).unwrap()[0];
    let from = &mov.operands[1];
    assert_eq!((from.operand_type, from.index_dimension), (CONSTANT_BUFFER, 2));
    assert_eq!(from.mask_or_swizzle, [2, 3, 0, 1]);
    assert_eq!((from.extended, from.extended_type, from.modifier), (1, EXTENDED_OPERAND_MODIFIER, 1));
    assert_eq!(from.index_type, [OPERAND_INDEX_IMMEDIATE32, OPERAND_INDEX_IMMEDIATE32_PLUS_RELATIVE, 0]);
    assert_eq!(from.index[0].reg_index[0], 1);
    let second = &from.index[1];
    assert_eq!((second.reg_index[0], second.rel_reg_type, second.rel_index), (7, TEMP, 3));
    assert_eq!((second.component_name, second.index_dimension), (1, 1));
}

#[test]
fn reads_what_extends_an_opcode() {
    // sample with offsets of -8, 7 and -1 texels, then a resource dimension and its return types
    let controls = EXTENDED_OPCODE_SAMPLE_CONTROLS | 8 << 9 | 7 << 13 | 0xf << 17 | 1 << 31;
    let dimension = EXTENDED_OPCODE_RESOURCE_DIM | 3 << 6 | 16 << 11 | 1 << 31;
    let types = EXTENDED_OPCODE_RESOURCE_RETURN_TYPE | 5 << 6 | 4 << 10 | 3 << 14 | 2 << 18;
    let operands = [temp_masked(0xf), 0, temp_masked(0xf), 1, temp_masked(0xf), 2, temp_masked(0xf), 3];
    let mut tokens = vec![opcode(OPCODE_SAMPLE, 12) | 1 << 31 | 1 << 13 | 0xf << 19, controls, dimension, types];
    tokens.extend_from_slice(&operands);
    let sample = decode_all(&program(5, 0, &tokens)).unwrap()[0];
    assert_eq!((sample.num_operands, sample.extended_opcode_count), (4, 3));
    assert_eq!(sample.texel_offset, [-8, 7, -1]);
    assert_eq!((sample.resource_dim_ex, sample.resource_dim_structure_stride_ex), (3, 16));
    assert_eq!(sample.resource_return_type_ex, [5, 4, 3, 2]);
    assert_eq!((sample.precise_mask, sample.saturate != 0), (0xf, true));
    assert_eq!(sample.operands[3].index[0].reg_index[0], 3);

    // a fourth extension is not read: the tokens after the third are the operands
    let mut tokens = vec![opcode(OPCODE_SAMPLE, 12) | 1 << 31, controls, controls, controls];
    tokens.extend_from_slice(&operands);
    assert_eq!(decode_all(&program(5, 0, &tokens)).unwrap()[0].extended_opcode_count, 3);
}

#[test]
fn a_declaration_has_a_space_from_5_1_on() {
    let sampler = TEMP << 12 | 1 << 20;
    for (minor, tokens, space) in [(0, 3, 0), (1, 4, 9)] {
        let bytes =
            program(5, minor, &[opcode(OPCODE_DCL_SAMPLER, tokens) | 1 << 11, sampler, 2, 9][..tokens as usize]);
        let declared = decode_all(&bytes).unwrap()[0];
        assert_eq!((declared.args[0], declared.args[1]), (1, space), "5.{minor}");
        assert_eq!(declared.operands[0].index[0].reg_index[0], 2);
    }
    // a constant buffer's size is its operand's second index before 5.1, and a token of its own from then on
    let buffer = CONSTANT_BUFFER << 12 | 2 << 20;
    let old = decode_all(&program(5, 0, &[opcode(OPCODE_DCL_CONSTANT_BUFFER, 4), buffer, 1, 12])).unwrap()[0];
    assert_eq!(old.args[..3], [0, 12, 0]);
    let buffer = CONSTANT_BUFFER << 12 | 3 << 20;
    let new = decode_all(&program(5, 1, &[opcode(OPCODE_DCL_CONSTANT_BUFFER, 7), buffer, 1, 1, 1, 12, 4])).unwrap()[0];
    assert_eq!(new.args[..3], [0, 12, 4]);
}

#[test]
fn custom_data_is_inside_the_program() {
    let class = 3 << 11;
    let bytes = program(5, 0, &[OPCODE_CUSTOMDATA | class, 6, 10, 11, 12, 13, opcode(OPCODE_RET, 1)]);
    let read = Program::read(&bytes).unwrap();
    let decoded: Vec<_> = read.instructions().map(Result::unwrap).collect();
    let data = &decoded[0].1;
    assert_eq!((data.args[0], data.length, data.data_offset, data.data_tokens), (3, 6, 4, 4));
    assert_eq!(read.data(data), [10u32, 11, 12, 13].iter().flat_map(|token| token.to_le_bytes()).collect::<Vec<_>>());
    assert_eq!(decoded[1].0, 8);

    // a length under its own two tokens is two tokens of no data
    let empty = decode_all(&program(5, 0, &[OPCODE_CUSTOMDATA, 0])).unwrap()[0];
    assert_eq!((empty.length, empty.data_tokens), (2, 0));
    // and one past the program is refused
    for length in [7, 1000, u32::MAX] {
        let bytes = program(5, 0, &[OPCODE_CUSTOMDATA | class, length, 10, 11, 12, 13]);
        assert_eq!(decode_all(&bytes).unwrap_err(), Error::InstructionLength);
    }
    assert_eq!(decode_all(&program(5, 0, &[OPCODE_CUSTOMDATA])).unwrap_err(), Error::PastEnd);
    // tokens that extend the opcode come before the length, and the data after it: not past the program
    let extended = [OPCODE_CUSTOMDATA | 1 << 31, 1 << 31, 1 << 31, 0, 6, 10];
    assert_eq!(decode_all(&program(5, 0, &extended)).unwrap_err(), Error::Table);
}

#[test]
fn a_table_is_what_is_left_of_its_instruction() {
    // an instruction longer or shorter than its table
    for length in [6, 8] {
        let table = [OPCODE_DCL_FUNCTION_TABLE | 1 << 31, length, 4, 3, 20, 21, 22, 23];
        assert_eq!(decode_all(&program(5, 0, &table)).unwrap_err(), Error::InstructionLength);
    }
    let interface = [opcode(OPCODE_DCL_INTERFACE, 5), 0, 1, 1 << 16 | 2, 30, 31];
    assert_eq!(decode_all(&program(5, 0, &interface)).unwrap_err(), Error::InstructionLength);
    let interface = [opcode(OPCODE_DCL_INTERFACE, 6), 0, 1, 1 << 16 | 2, 30, 31];
    assert_eq!(decode_all(&program(5, 0, &interface)).unwrap()[0].data_tokens, 2);
}

#[test]
fn a_table_is_inside_the_program() {
    // a function table of three functions, its length in the token after the opcode
    let table = [OPCODE_DCL_FUNCTION_TABLE | 1 << 31, 7, 4, 3, 20, 21, 22];
    let read = decode_all(&program(5, 0, &table)).unwrap()[0];
    assert_eq!((read.length, read.args[0], read.args[1], read.data_offset, read.data_tokens), (7, 4, 3, 6, 3));
    for count in [4, 1000, u32::MAX] {
        let mut tokens = table;
        tokens[3] = count;
        assert_eq!(decode_all(&program(5, 0, &tokens)).unwrap_err(), Error::Table);
    }
    let interface = [OPCODE_DCL_INTERFACE | 1 << 31 | 1 << 11, 7, 0x10005, 2, 3 << 16 | 2, 30, 31];
    let read = decode_all(&program(5, 0, &interface)).unwrap()[0];
    assert_eq!(read.args[..5], [1, 5, 2, 2, 3]);
    assert_eq!((read.data_offset, read.data_tokens), (7, 2));
    let mut tokens = interface;
    tokens[4] = 3 << 16 | 3;
    assert_eq!(decode_all(&program(5, 0, &tokens)).unwrap_err(), Error::Table);
}

#[test]
fn refuses_what_a_program_says_of_its_length() {
    let good = program(5, 0, &[opcode(OPCODE_RET, 1)]);
    assert!(Program::read(&good).is_ok());
    assert_eq!(Program::read(&good[..7]).unwrap_err(), Error::TooShort);
    assert_eq!(Program::read(&good[..11]).unwrap_err(), Error::ProgramLength);
    for length in [0u32, 1, 4, u32::MAX / 4 + 1, u32::MAX] {
        let mut bytes = good.clone();
        bytes[4..8].copy_from_slice(&length.to_le_bytes());
        assert_eq!(Program::read(&bytes).unwrap_err(), Error::ProgramLength, "{length}");
    }
    // a blob may be longer than its program: what is after the program is not read
    let mut longer = good.clone();
    longer.extend_from_slice(&[0xff; 9]);
    assert_eq!(decode_all(&longer).unwrap().len(), 1);
    let program = Program::read(&good).unwrap();
    for offset in [0, 1, 3, usize::MAX] {
        assert_eq!(program.decode(offset).unwrap_err(), Error::Offset);
    }
}

#[test]
fn refuses_an_instruction_that_does_not_fit() {
    // no length: the parser this replaces read the same instruction again without end
    assert_eq!(decode_all(&program(5, 0, &[opcode(OPCODE_RET, 0)])).unwrap_err(), Error::InstructionLength);
    assert_eq!(decode_all(&program(5, 0, &[opcode(OPCODE_RET, 2)])).unwrap_err(), Error::InstructionLength);
    assert_eq!(decode_all(&program(5, 0, &[opcode(NUM_OPCODES, 1)])).unwrap_err(), Error::Opcode);
    assert_eq!(decode_all(&program(5, 0, &[opcode(0x7ff, 1)])).unwrap_err(), Error::Opcode);
    // a selection mode that is none
    let operand = TEMP << 12 | OPERAND_4_COMPONENT | 3 << 2 | 1 << 20;
    let bytes = program(5, 0, &[opcode(OPCODE_MOV, 5), operand, 0, operand, 0]);
    assert_eq!(decode_all(&bytes).unwrap_err(), Error::ComponentSelection);
    // operands past the end, at every place the program can stop
    let whole = [opcode(OPCODE_MOV, 8), temp_masked(0x7), 2, IMMEDIATE_VEC4, 1, 2, 3, 4];
    for kept in 1..whole.len() {
        let mut tokens = whole[..kept].to_vec();
        tokens[0] = opcode(OPCODE_MOV, kept as u32);
        assert_eq!(decode_all(&program(5, 0, &tokens)).unwrap_err(), Error::PastEnd, "{kept} tokens");
    }
}

#[test]
fn an_index_is_not_read_from_registers_without_end() {
    // r[r[r[...]]]: each index read from the next register
    let relative = TEMP << 12 | 1 << 20 | OPERAND_INDEX_RELATIVE << 22;
    let nested = |depth: usize| {
        let mut tokens = vec![opcode(OPCODE_DISCARD, depth as u32 + 3)];
        tokens.extend(std::iter::repeat_n(relative, depth));
        tokens.extend_from_slice(&[temp_select(0), 5]);
        program(5, 0, &tokens)
    };
    let read = decode_all(&nested(1)).unwrap()[0];
    assert_eq!((read.operands[0].index[0].rel_reg_type, read.operands[0].index[0].rel_index), (TEMP, 5));
    assert!(decode_all(&nested(MAX_INDEX_NESTING as usize)).is_ok());
    assert_eq!(decode_all(&nested(MAX_INDEX_NESTING as usize + 1)).unwrap_err(), Error::IndexNesting);
    assert_eq!(decode_all(&nested(100_000)).unwrap_err(), Error::IndexNesting);
}

#[test]
fn tokens_of_any_value_are_read_inside_the_program() {
    // xorshift: the same programs every run
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as u32
    };
    let (mut decoded, mut refused) = (0u32, 0u32);
    for _ in 0..200_000 {
        let count = random() % 24 + 1;
        let mut tokens: Vec<u32> = (0..count).map(|_| random()).collect();
        // half the time an opcode the format has, and a length that could be right
        if random() % 2 == 0 {
            tokens[0] = (random() % NUM_OPCODES) | ((random() % (count + 2)) << 24) | (random() & 0x80f8_3800);
        }
        // and small tokens, which are lengths, counts and operands without an extension
        for token in &mut tokens[1..] {
            if random() % 3 == 0 {
                *token &= 0x0030_f0ff;
            }
        }
        let bytes = program(5, random() % 2, &tokens);
        let program = Program::read(&bytes).unwrap();
        for result in program.instructions() {
            match result {
                Ok((offset, instruction)) => {
                    decoded += 1;
                    assert!(instruction.length >= 1 && offset + instruction.length as usize <= program.len());
                    assert!(instruction.data_offset as usize + instruction.data_tokens as usize <= program.len());
                    assert!(instruction.num_operands <= MAX_INSTRUCTION_OPERANDS);
                    let _ = program.data(&instruction);
                }
                Err(_) => refused += 1,
            }
        }
    }
    // both happen, so both are tested
    assert!(decoded > 10_000 && refused > 10_000, "{decoded} decoded, {refused} refused");
}
