/* What shaders arrive in, read in Rust (rust/dxbc): the DXBC container and the
 * signatures in it. libs/DXBCParser's CDXBCParser and CSignatureParser are over
 * these.
 *
 * The Mac side and the native build link them. A Windows module calls them in
 * winemetal.dll, which has the Windows side's Rust (rust/pe): built with
 * MULLION_DXBC_THROUGH_WINEMETAL, the names below are winemetal.dll's exports.
 */
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* the layout of a signature's parameters, which its blob's FourCC says */
enum mullion_dxbc_signature_format {
  MULLION_DXBC_SIGNATURE_V4 = 0,    /* ISGN, OSGN, PCSG */
  MULLION_DXBC_SIGNATURE_V5 = 1,    /* OSG5 */
  MULLION_DXBC_SIGNATURE_V11_1 = 2, /* ISG1, OSG1, PSG1 */
};

enum mullion_dxbc_result {
  MULLION_DXBC_OK = 0,
  MULLION_DXBC_INVALID = 1,
  MULLION_DXBC_TOO_SMALL = 2,
};

struct mullion_dxbc_signature_info {
  uint32_t parameters;
  /* read by stream: one past the last stream that has a parameter, and how many
   * parameters, in order, each has */
  uint32_t streams;
  uint32_t stream_parameters[4];
  /* the size of the block the signature is written into */
  size_t bytes;
};

/* COperandIndex (ShaderBinary.h): one of an operand's register indices */
struct mullion_dxbc_operand_index {
  uint32_t reg_index[2];    /* the immediate index: one token, or the two of a
                               64-bit one */
  uint32_t rel_reg_type;    /* of an index read from a register: that register's
                               operand type */
  uint32_t component_name;  /* and the component of it that is read */
  uint32_t index_dimension; /* and how many indices it has itself */
  uint32_t min_precision;
  uint32_t rel_index; /* and its first and second index */
  uint32_t rel_index1;
};

/* COperandBase */
struct mullion_dxbc_operand {
  uint32_t type;
  uint32_t num_components;
  uint32_t component_selection;
  uint32_t extended;
  uint32_t modifier;
  uint32_t min_precision;
  uint32_t nonuniform;
  uint32_t extended_type;
  union {
    uint32_t write_mask;
    uint8_t swizzle[4];
  };
  uint32_t component_name;
  uint32_t value[4];
  uint32_t index_type[3];
  uint32_t index_dimension;
  struct mullion_dxbc_operand_index index[3];
};

/* What CInstruction has of an instruction. `args` is what the opcode declares
 * or says beside its operands: the fields of that opcode's structure in
 * ShaderBinary.h, in their order (CResourceDecl: the dimension, four return
 * types, the sample count, the space), a bool as 0 or 1 and CSyncFlags as the
 * token's flags. A test (if, breakc, continuec, retc, discard, callc) and a
 * return type (resinfo, sampleinfo) are args[0]. */
struct mullion_dxbc_instruction {
  uint32_t opcode;
  uint32_t length; /* in tokens: the next instruction starts this far after this
                      one's start, inside the program */
  uint32_t num_operands;
  uint32_t extended_opcode_count;
  uint32_t precise_mask;
  uint32_t saturate;
  uint32_t opcode_ex[3];
  int8_t texel_offset[3];
  uint32_t resource_dim_ex;
  uint32_t resource_dim_structure_stride_ex;
  uint32_t resource_return_type_ex[4];
  uint32_t args[8];
  /* custom data, a function table's functions or an interface's tables: where
   * in the program, in tokens from its start, and how many tokens. inside the
   * program. */
  uint32_t data_offset;
  uint32_t data_tokens;
  struct mullion_dxbc_operand operands[8];
};

#ifdef __cplusplus
static_assert(sizeof(struct mullion_dxbc_operand_index) == 32 &&
                  sizeof(struct mullion_dxbc_operand) == 168 &&
                  sizeof(struct mullion_dxbc_instruction) == 104 + 8 * 168,
              "rust/dxbc/src/tokens.rs has the same structures");
#endif

#ifdef MULLION_DXBC_THROUGH_WINEMETAL
#define mullion_dxbc_container_valid WMTDxbcContainerValid
#define mullion_dxbc_read_signature WMTDxbcReadSignature
#define mullion_dxbc_program_tokens WMTDxbcProgramTokens
#define mullion_dxbc_decode_instruction WMTDxbcDecodeInstruction
#define MULLION_DXBC_API __declspec(dllimport)
#else
#define MULLION_DXBC_API
#endif

/* 1 when `size` bytes at `container` are a DXBC container whose index and blobs
 * are all inside it, each blob right after the one before */
MULLION_DXBC_API int32_t mullion_dxbc_container_valid(const uint8_t *container,
                                                      uint32_t size);

/* Reads the `size` bytes of a signature blob. `by_stream` keeps each
 * parameter's stream (a geometry shader's outputs): streams come in order, and
 * registers rise within a stream; otherwise every parameter is stream 0's and
 * registers rise over all of them.
 *
 * With no `block`, fills `info` and writes nothing. With one of at least
 * `info->bytes`, writes the signature into it: a D3D11_SIGNATURE_PARAMETER
 * (DXBCUtils.h) for each parameter, then a UINT for each, the sum of its name's
 * characters in lower case, then the names, which the parameters point at.
 * `block` is aligned for the first. */
MULLION_DXBC_API int32_t mullion_dxbc_read_signature(
    const uint8_t *blob, uint32_t size, uint32_t format, uint32_t by_stream,
    uint8_t *block, size_t block_size,
    struct mullion_dxbc_signature_info *info);

/* How many tokens the program in the `size` bytes of a shader's code blob
 * (SHDR, SHEX) is, or 0 when they are not a program: the length it gives itself
 * is under its own two tokens or past the blob. */
MULLION_DXBC_API uint32_t mullion_dxbc_program_tokens(const uint8_t *blob,
                                                      uint32_t size);

/* Decodes the instruction `offset` tokens into the program of `tokens` tokens
 * (a length mullion_dxbc_program_tokens gave), the first at 2. Nothing outside
 * the program is read: MULLION_DXBC_INVALID for an instruction that asks for
 * more than the program has, for an opcode the format does not have, and for a
 * length of zero. */
MULLION_DXBC_API int32_t mullion_dxbc_decode_instruction(
    const uint8_t *program, uint32_t tokens, uint32_t offset,
    struct mullion_dxbc_instruction *instruction);

#ifdef __cplusplus
}
#endif
