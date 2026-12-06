//! The token format's bit fields, values and operand counts. Written by rust/dxbc/tools/gen_format.cpp from
//! Microsoft's header (libs/DXBCParser/d3d12tokenizedprogramformat.hpp) and table (ShaderBinary.cpp): not edited
//! by hand.

/// The bits of a token a value is in, and how far down they are shifted.
#[derive(Debug, Clone, Copy)]
pub struct Field {
    mask: u32,
    shift: u32,
}

impl Field {
    pub const fn new(mask: u32, shift: u32) -> Self {
        Self { mask, shift }
    }

    pub const fn of(self, token: u32) -> u32 {
        (token & self.mask) >> self.shift
    }
}

// the program's first token
pub const PROGRAM_TYPE: Field = Field::new(0xffff0000, 16);
pub const PROGRAM_MAJOR_VERSION: Field = Field::new(0x000000f0, 4);
pub const PROGRAM_MINOR_VERSION: Field = Field::new(0x0000000f, 0);

// an instruction's first token
pub const OPCODE_TYPE: Field = Field::new(0x000007ff, 0);
pub const INSTRUCTION_LENGTH: Field = Field::new(0x7f000000, 24);
pub const OPCODE_EXTENDED: Field = Field::new(0x80000000, 31);
pub const INSTRUCTION_PRECISE_VALUES: Field = Field::new(0x00780000, 19);
pub const INSTRUCTION_SATURATE: Field = Field::new(0x00002000, 0);
pub const INSTRUCTION_TEST_BOOLEAN: Field = Field::new(0x00040000, 18);
pub const INSTRUCTION_RETURN_TYPE: Field = Field::new(0x00001800, 11);
pub const RESINFO_RETURN_TYPE: Field = Field::new(0x00001800, 11);
pub const SYNC_FLAGS: Field = Field::new(0x00007800, 0);
pub const CUSTOMDATA_CLASS: Field = Field::new(0xfffff800, 11);
pub const RESOURCE_DIMENSION: Field = Field::new(0x0000f800, 11);
pub const RESOURCE_SAMPLE_COUNT: Field = Field::new(0x007f0000, 16);
pub const RESOURCE_FLAGS: Field = Field::new(0x00830000, 0);
pub const SAMPLER_MODE: Field = Field::new(0x00007800, 11);
pub const INPUT_INTERPOLATION_MODE: Field = Field::new(0x00007800, 11);
pub const CONSTANT_BUFFER_ACCESS_PATTERN: Field = Field::new(0x00000800, 11);
pub const GS_OUTPUT_PRIMITIVE_TOPOLOGY: Field = Field::new(0x0001f800, 11);
pub const GS_INPUT_PRIMITIVE: Field = Field::new(0x0001f800, 11);
pub const GLOBAL_FLAGS: Field = Field::new(0x00fff800, 0);
pub const INPUT_CONTROL_POINT_COUNT: Field = Field::new(0x0001f800, 11);
pub const OUTPUT_CONTROL_POINT_COUNT: Field = Field::new(0x0001f800, 11);
pub const TESS_DOMAIN: Field = Field::new(0x00001800, 11);
pub const TESS_PARTITIONING: Field = Field::new(0x00003800, 11);
pub const TESS_OUTPUT_PRIMITIVE: Field = Field::new(0x00003800, 11);
pub const INTERFACE_INDEXED_BIT: Field = Field::new(0x00000800, 11);

// tokens after it
pub const EXTENDED_OPCODE_TYPE: Field = Field::new(0x0000003f, 0);
pub const ADDRESS_OFFSET: [Field; 3] =
    [Field::new(0x00001e00, 9), Field::new(0x0001e000, 13), Field::new(0x001e0000, 17)];
pub const EXTENDED_RESOURCE_DIMENSION: Field = Field::new(0x000007c0, 6);
pub const EXTENDED_RESOURCE_DIMENSION_STRUCTURE_STRIDE: Field = Field::new(0x007ff800, 11);
pub const EXTENDED_RESOURCE_RETURN_TYPE: [Field; 4] =
    [Field::new(0x000003c0, 6), Field::new(0x00003c00, 10), Field::new(0x0003c000, 14), Field::new(0x003c0000, 18)];
pub const RESOURCE_RETURN_TYPE: [Field; 4] =
    [Field::new(0x0000000f, 0), Field::new(0x000000f0, 4), Field::new(0x00000f00, 8), Field::new(0x0000f000, 12)];
pub const NAME: Field = Field::new(0x0000ffff, 0);
pub const INTERFACE_TABLE_LENGTH: Field = Field::new(0x0000ffff, 0);
pub const INTERFACE_ARRAY_LENGTH: Field = Field::new(0xffff0000, 16);

// an operand's first token
pub const OPERAND_TYPE: Field = Field::new(0x000ff000, 12);
pub const OPERAND_NUM_COMPONENTS: Field = Field::new(0x00000003, 0);
pub const OPERAND_EXTENDED: Field = Field::new(0x80000000, 31);
pub const OPERAND_4_COMPONENT_SELECTION_MODE: Field = Field::new(0x0000000c, 2);
pub const OPERAND_4_COMPONENT_MASK: Field = Field::new(0x000000f0, 0);
pub const OPERAND_4_COMPONENT_SWIZZLE_SOURCE: [Field; 4] =
    [Field::new(0x00000030, 4), Field::new(0x000000c0, 6), Field::new(0x00000300, 8), Field::new(0x00000c00, 10)];
pub const OPERAND_4_COMPONENT_SELECT_1: Field = Field::new(0x00000030, 4);
pub const OPERAND_INDEX_DIMENSION: Field = Field::new(0x00300000, 20);
pub const OPERAND_INDEX_REPRESENTATION: [Field; 3] =
    [Field::new(0x00c00000, 22), Field::new(0x06000000, 25), Field::new(0x30000000, 28)];

// and its second, when it is extended
pub const EXTENDED_OPERAND_TYPE: Field = Field::new(0x0000003f, 0);
pub const OPERAND_MODIFIER: Field = Field::new(0x00003fc0, 6);
pub const OPERAND_MIN_PRECISION: Field = Field::new(0x0001c000, 14);
pub const OPERAND_NON_UNIFORM: Field = Field::new(0x00020000, 17);

// values of those fields
pub const OPERAND_TYPE_IMMEDIATE32: u32 = 4;
pub const OPERAND_TYPE_IMMEDIATE64: u32 = 5;
pub const OPERAND_1_COMPONENT: u32 = 1;
pub const OPERAND_4_COMPONENT: u32 = 2;
pub const OPERAND_4_COMPONENT_MASK_MODE: u32 = 0;
pub const OPERAND_4_COMPONENT_SWIZZLE_MODE: u32 = 1;
pub const OPERAND_4_COMPONENT_SELECT_1_MODE: u32 = 2;
pub const OPERAND_4_COMPONENT_MASK_X: u32 = 16;
pub const OPERAND_4_COMPONENT_MASK_Y: u32 = 32;
pub const OPERAND_4_COMPONENT_MASK_Z: u32 = 64;
pub const OPERAND_4_COMPONENT_MASK_ALL: u32 = 240;
pub const COMPONENT_X: u32 = 0;
pub const OPERAND_INDEX_0D: u32 = 0;
pub const OPERAND_INDEX_3D: u32 = 3;
pub const OPERAND_INDEX_IMMEDIATE32: u32 = 0;
pub const OPERAND_INDEX_IMMEDIATE64: u32 = 1;
pub const OPERAND_INDEX_RELATIVE: u32 = 2;
pub const OPERAND_INDEX_IMMEDIATE32_PLUS_RELATIVE: u32 = 3;
pub const EXTENDED_OPERAND_MODIFIER: u32 = 1;
pub const EXTENDED_OPCODE_SAMPLE_CONTROLS: u32 = 1;
pub const EXTENDED_OPCODE_RESOURCE_DIM: u32 = 2;
pub const EXTENDED_OPCODE_RESOURCE_RETURN_TYPE: u32 = 3;
pub const MAX_SIMULTANEOUS_EXTENDED_OPCODES: u32 = 3;
pub const MAX_INSTRUCTION_OPERANDS: u32 = 8;

// the opcodes that are read in a way of their own
pub const OPCODE_CUSTOMDATA: u32 = 53;
pub const OPCODE_DCL_FUNCTION_BODY: u32 = 144;
pub const OPCODE_DCL_FUNCTION_TABLE: u32 = 145;
pub const OPCODE_DCL_INTERFACE: u32 = 146;
pub const OPCODE_INTERFACE_CALL: u32 = 120;
pub const OPCODE_DCL_RESOURCE: u32 = 88;
pub const OPCODE_DCL_SAMPLER: u32 = 90;
pub const OPCODE_DCL_STREAM: u32 = 143;
pub const OPCODE_DCL_TEMPS: u32 = 104;
pub const OPCODE_DCL_INDEXABLE_TEMP: u32 = 105;
pub const OPCODE_DCL_INPUT: u32 = 95;
pub const OPCODE_DCL_OUTPUT: u32 = 101;
pub const OPCODE_DCL_INPUT_SIV: u32 = 97;
pub const OPCODE_DCL_INPUT_SGV: u32 = 96;
pub const OPCODE_DCL_INPUT_PS: u32 = 98;
pub const OPCODE_DCL_INPUT_PS_SIV: u32 = 100;
pub const OPCODE_DCL_INPUT_PS_SGV: u32 = 99;
pub const OPCODE_DCL_OUTPUT_SIV: u32 = 103;
pub const OPCODE_DCL_OUTPUT_SGV: u32 = 102;
pub const OPCODE_DCL_INDEX_RANGE: u32 = 91;
pub const OPCODE_DCL_CONSTANT_BUFFER: u32 = 89;
pub const OPCODE_DCL_GS_OUTPUT_PRIMITIVE_TOPOLOGY: u32 = 92;
pub const OPCODE_DCL_GS_INPUT_PRIMITIVE: u32 = 93;
pub const OPCODE_DCL_MAX_OUTPUT_VERTEX_COUNT: u32 = 94;
pub const OPCODE_DCL_GS_INSTANCE_COUNT: u32 = 206;
pub const OPCODE_DCL_GLOBAL_FLAGS: u32 = 106;
pub const OPCODE_DCL_INPUT_CONTROL_POINT_COUNT: u32 = 147;
pub const OPCODE_DCL_OUTPUT_CONTROL_POINT_COUNT: u32 = 148;
pub const OPCODE_DCL_TESS_DOMAIN: u32 = 149;
pub const OPCODE_DCL_TESS_PARTITIONING: u32 = 150;
pub const OPCODE_DCL_TESS_OUTPUT_PRIMITIVE: u32 = 151;
pub const OPCODE_DCL_HS_MAX_TESSFACTOR: u32 = 152;
pub const OPCODE_DCL_HS_FORK_PHASE_INSTANCE_COUNT: u32 = 153;
pub const OPCODE_DCL_HS_JOIN_PHASE_INSTANCE_COUNT: u32 = 154;
pub const OPCODE_DCL_THREAD_GROUP: u32 = 155;
pub const OPCODE_DCL_UNORDERED_ACCESS_VIEW_TYPED: u32 = 156;
pub const OPCODE_DCL_UNORDERED_ACCESS_VIEW_RAW: u32 = 157;
pub const OPCODE_DCL_UNORDERED_ACCESS_VIEW_STRUCTURED: u32 = 158;
pub const OPCODE_DCL_THREAD_GROUP_SHARED_MEMORY_RAW: u32 = 159;
pub const OPCODE_DCL_THREAD_GROUP_SHARED_MEMORY_STRUCTURED: u32 = 160;
pub const OPCODE_DCL_RESOURCE_RAW: u32 = 161;
pub const OPCODE_DCL_RESOURCE_STRUCTURED: u32 = 162;
pub const OPCODE_SYNC: u32 = 190;
pub const OPCODE_RESINFO: u32 = 61;
pub const OPCODE_SAMPLE_INFO: u32 = 111;
pub const OPCODE_IF: u32 = 31;
pub const OPCODE_BREAKC: u32 = 3;
pub const OPCODE_CONTINUEC: u32 = 8;
pub const OPCODE_RETC: u32 = 63;
pub const OPCODE_DISCARD: u32 = 13;
pub const OPCODE_CALLC: u32 = 5;
pub const OPCODE_NOP: u32 = 58;
pub const OPCODE_ADD: u32 = 0;
pub const OPCODE_MOV: u32 = 54;
pub const OPCODE_RET: u32 = 62;
pub const OPCODE_SAMPLE: u32 = 69;
pub const NUM_OPCODES: u32 = 236;

/// How many operands each opcode has, by its number.
pub const OPERAND_COUNTS: [u8; NUM_OPCODES as usize] = [
    3, 3, 0, 1, 1, 2, 1, 0, 1, 0, 0, 2, 2, 1, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 3, 2, 2, 2, 2, 3, 3, 1, 3, 3, 3, 4, 3, 3,
    4, 3, 2, 3, 3, 2, 1, 3, 4, 2, 0, 3, 4, 3, 3, 0, 2, 4, 3, 3, 0, 2, 3, 3, 0, 1, 2, 2, 2, 2, 2, 4, 5, 5, 5, 6, 5, 2,
    1, 3, 4, 3, 3, 4, 4, 3, 3, 3, 2, 3, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 4, 4, 3, 2, 0, 0,
    0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 2, 5, 5, 6, 2, 2, 2, 4, 4, 2, 2, 2, 2, 4, 4, 5, 2, 5, 1, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 3, 3, 3, 3, 4, 4, 3, 3, 3, 4, 3, 3, 3, 3, 3, 2, 2, 4, 4, 4, 4, 4, 5, 4, 4, 4, 4,
    0, 3, 3, 3, 3, 3, 3, 3, 3, 2, 4, 2, 2, 3, 3, 2, 0, 0, 0, 0, 3, 4, 2, 4, 2, 2, 2, 2, 0, 5, 6, 6, 7, 4, 5, 4, 4, 5,
    6, 6, 6, 7, 8, 7, 2, 0,
];
