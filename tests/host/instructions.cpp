// contract: CShaderCodeParser gives the same instruction whichever decoder
// reads it: the one in Rust (rust/dxbc, which the parser uses), and the class's
// own, which MULLION_DXBC_RUST=0 keeps. every instruction of each shader given
// is decoded by both and compared whole: each field, each operand, and what a
// custom data block, a function table and an interface declaration point to.
// then the same of shaders with tokens changed, where the one in Rust has
// decoded them: what it refuses, it refuses at the instruction, and the parser
// is at the end of the shader. arguments: shaders, and directories of them
#include "DXBCParser/BlobContainer.h"
#include "DXBCParser/ShaderBinary.h"
#include <cstdio>
#include <cstring>
#include <dirent.h>
#include <string>
#include <vector>

using namespace microsoft;
using namespace microsoft::D3D10ShaderBinary;

static unsigned long long instructions, differences, mutants, mutants_decoded;
static uint64_t state = 0x9e3779b97f4a7c15ull;
static uint64_t random64() {
  state ^= state << 13;
  state ^= state >> 7;
  state ^= state << 17;
  return state;
}

// what the pointer of an instruction's union points to, and the bytes of it
static std::pair<void **, size_t> pointee(CInstruction &inst) {
  switch (inst.m_OpCode) {
  case D3D10_SB_OPCODE_CUSTOMDATA:
    return {&inst.m_CustomData.pData, inst.m_CustomData.DataSizeInBytes};
  case D3D11_SB_OPCODE_DCL_FUNCTION_TABLE:
    return {(void **)&inst.m_FunctionTableDecl.pFunctionIdentifiers,
            inst.m_FunctionTableDecl.TableLength * 4ull};
  case D3D11_SB_OPCODE_DCL_INTERFACE:
    return {(void **)&inst.m_InterfaceDecl.pFunctionTableIdentifiers,
            inst.m_InterfaceDecl.TableLength * 4ull};
  default:
    return {nullptr, 0};
  }
}

static bool same(CInstruction &a, CInstruction &b) {
  if (a.m_OpCode != b.m_OpCode)
    return false;
  auto [pa, na] = pointee(a);
  auto [pb, nb] = pointee(b);
  if (na != nb || (na && (!*pa || !*pb || memcmp(*pa, *pb, na))))
    return false;
  // the rest byte for byte (Clear zeroes an instruction whole), without the
  // pointers
  std::vector<uint8_t> ca(sizeof(CInstruction)), cb(sizeof(CInstruction));
  memcpy(ca.data(), (void *)&a, ca.size());
  memcpy(cb.data(), (void *)&b, cb.size());
  auto blank = [](std::vector<uint8_t> &copy, CInstruction &inst, void *field) {
    memset(copy.data() + ((uint8_t *)field - (uint8_t *)&inst), 0,
           sizeof(void *));
  };
  if (pa) {
    blank(ca, a, pa);
    blank(cb, b, pb);
  }
  if (a.m_OpCode == D3D11_SB_OPCODE_INTERFACE_CALL) {
    if (a.m_InterfaceCall.pInterfaceOperand != a.m_Operands ||
        b.m_InterfaceCall.pInterfaceOperand != b.m_Operands)
      return false;
    blank(ca, a, &a.m_InterfaceCall.pInterfaceOperand);
    blank(cb, b, &b.m_InterfaceCall.pInterfaceOperand);
  }
  return ca == cb;
}

static bool is_message(const CInstruction &inst) {
  return inst.m_OpCode == D3D10_SB_OPCODE_CUSTOMDATA &&
         inst.m_CustomData.Type == D3D11_SB_CUSTOMDATA_SHADER_MESSAGE;
}

// the program decoded in Rust alone: whether every instruction of it decoded,
// and none is a shader message, whose operands only the class's own decoder
// reads
static bool decodes(const std::vector<uint32_t> &program) {
  CShaderCodeParser parser(program.data(), program.size() * 4);
  parser.SetDecoder(true);
  if (parser.Failed())
    return false;
  while (!parser.EndOfShader()) {
    CInstruction inst;
    parser.ParseInstruction(&inst);
    if (parser.Failed()) {
      if (!parser.EndOfShader() || inst.m_OpCode != D3D10_SB_OPCODE_NOP) {
        printf("a refused instruction did not end the shader with a nop\n");
        differences++;
      }
      return false;
    }
    if (is_message(inst))
      return false;
  }
  return true;
}

static void compare(const std::vector<uint32_t> &program, const char *name) {
  CShaderCodeParser rust(program.data(), program.size() * 4),
      own(program.data(), program.size() * 4);
  rust.SetDecoder(true);
  own.SetDecoder(false);
  while (!rust.EndOfShader() && !own.EndOfShader()) {
    unsigned at = rust.CurrentTokenOffset();
    CInstruction a, b;
    rust.ParseInstruction(&a);
    own.ParseInstruction(&b);
    instructions++;
    if (rust.Failed() || !same(a, b) ||
        rust.CurrentTokenOffset() != own.CurrentTokenOffset()) {
      if (differences++ < 20)
        printf("%s: token %u, opcode %u and %u, then at %u and %u%s\n", name,
               at, a.m_OpCode, b.m_OpCode, rust.CurrentTokenOffset(),
               own.CurrentTokenOffset(), rust.Failed() ? ", refused" : "");
      return;
    }
  }
  if (rust.EndOfShader() != own.EndOfShader() && differences++ < 20)
    printf("%s: one decoder ends before the other\n", name);
}

static void shader(const std::string &path, unsigned mutations) {
  FILE *file = fopen(path.c_str(), "rb");
  if (!file) {
    printf("%s: not read\n", path.c_str());
    differences++;
    return;
  }
  std::vector<uint8_t> bytes;
  uint8_t buffer[65536];
  for (size_t got; (got = fread(buffer, 1, sizeof(buffer), file));)
    bytes.insert(bytes.end(), buffer, buffer + got);
  fclose(file);
  CDXBCParser container;
  if (FAILED(container.ReadDXBC(bytes.data(), bytes.size())))
    return;
  UINT blob = container.FindNextMatchingBlob(DXBC_GenericShaderEx);
  if (blob == DXBC_BLOB_NOT_FOUND)
    blob = container.FindNextMatchingBlob(DXBC_GenericShader);
  if (blob == DXBC_BLOB_NOT_FOUND)
    return;
  std::vector<uint32_t> program(container.GetBlobSize(blob) / 4);
  memcpy(program.data(), container.GetBlob(blob), program.size() * 4);
  if (!decodes(program)) {
    // a shader message, which no shader given has
    printf("%s: does not decode in Rust\n", path.c_str());
    differences++;
    return;
  }
  compare(program, path.c_str());
  for (unsigned i = 0; i < mutations; i++) {
    auto mutant = program;
    for (unsigned changes = 1 + random64() % 3; changes; changes--) {
      // not the program's length: the class's own decoder takes its end from it
      size_t at = 2 + random64() % (mutant.size() - 2);
      switch (random64() % 3) {
      case 0:
        mutant[at] ^= 1u << (random64() % 32);
        break;
      case 1:
        mutant[at] = (uint32_t)random64();
        break;
      default:
        mutant[at] = mutant[2 + random64() % (mutant.size() - 2)];
        break;
      }
    }
    mutants++;
    if (!decodes(mutant))
      continue;
    mutants_decoded++;
    compare(mutant, path.c_str());
  }
}

// programs of one instruction each and a ret, of every opcode the format has:
// the opcode's token with the length the instruction is given, then tokens that
// are zero, small, an operand's or anything. those that decode in Rust are
// compared, and each opcode has to have been
static unsigned made_up() {
  unsigned opcodes = 0;
  for (unsigned opcode = 0; opcode < D3D10_SB_NUM_OPCODES; opcode++) {
    unsigned long long before = instructions;
    for (unsigned attempt = 0; attempt < 4000; attempt++) {
      unsigned length = 1 + random64() % 14;
      static const uint32_t versions[] = {0x40, 0x41, 0x50, 0x51};
      std::vector<uint32_t> program{
          uint32_t(random64() % 6) << 16 | versions[random64() % 4], 0,
          opcode | uint32_t(random64() % 16 == 0) << 31 | length << 24 |
              uint32_t(random64() & 0x00fff800)};
      for (unsigned i = 1; i < length; i++) {
        switch (random64() % 6) {
        case 0:
          program.push_back(0);
          break;
        case 1:
        case 2:
          program.push_back(random64() % (length + 2));
          break;
        case 3:
          program.push_back(random64());
          break;
        default:
          // an operand: of any type, with up to three indices that are
          // immediate more often than relative
          program.push_back(uint32_t(random64()) & 0x7fffffff &
                            ~(random64() % 4 ? 0x7fc00000u : 0u));
          break;
        }
      }
      program.push_back(D3D10_SB_OPCODE_RET | 1u << 24);
      program[1] = program.size();
      mutants++;
      if (!decodes(program))
        continue;
      mutants_decoded++;
      compare(program, "a made-up program");
    }
    if (instructions != before)
      opcodes++;
    else
      printf("no instruction of opcode %u decoded\n", opcode);
  }
  return opcodes;
}

int main(int argc, char **argv) {
  unsigned mutations = 2000, shaders = 0;
  for (int i = 1; i < argc; i++) {
    if (!strncmp(argv[i], "--mutations=", 12)) {
      mutations = atoi(argv[i] + 12);
      continue;
    }
    if (DIR *dir = opendir(argv[i])) {
      while (dirent *entry = readdir(dir))
        if (entry->d_name[0] != '.')
          shader(std::string(argv[i]) + "/" + entry->d_name, mutations),
              shaders++;
      closedir(dir);
    } else {
      shader(argv[i], mutations), shaders++;
    }
  }
  unsigned opcodes = made_up();
  printf("%u shaders, %u of %u opcodes, %llu instructions, %llu of %llu "
         "changed and made-up programs decoded\n",
         shaders, opcodes, (unsigned)D3D10_SB_NUM_OPCODES, instructions,
         mutants_decoded, mutants);
  if (opcodes != D3D10_SB_NUM_OPCODES)
    differences++;
  printf("%s: %llu wrong results\n", differences ? "failed" : "passed",
         differences);
  return differences != 0;
}
