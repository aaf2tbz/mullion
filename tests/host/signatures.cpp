// contract: CSignatureParser and CSignatureParser5 give what a container's
// signature blobs say, and refuse a blob that says something of itself that is
// not so. the blobs are read in Rust (rust/dxbc, whose own tests have each
// field and each refusal); this is the C++ classes over it, as the converter
// and Direct3D use them: which blob a stage's signature is taken from, a
// signature by stream, names found whatever their case, and a parser read into
// twice. each container ends where a page the process may not read begins, so a
// read past it ends the test
#include "DXBCParser/BlobContainer.h"
#include "DXBCParser/DXBCUtils.h"
#include <cstdio>
#include <cstring>
#include <string>
#include <sys/mman.h>
#include <unistd.h>
#include <vector>

using namespace microsoft;

static int failures;
#define EXPECT(condition)                                                      \
  do {                                                                         \
    if (!(condition)) {                                                        \
      printf("line %d: %s\n", __LINE__, #condition);                           \
      failures++;                                                              \
    }                                                                          \
  } while (0)

struct Parameter {
  uint32_t stream;
  const char *name;
  uint32_t index, system_value, type, reg;
  uint8_t mask, rw;
  uint32_t precision;
};

// 4: ISGN, OSGN and PCSG's layout; 5: OSG5's, a stream before; 11: ISG1, OSG1
// and PSG1's, a minimum precision after
static std::vector<uint8_t>
signature(int format, const std::vector<Parameter> &parameters) {
  size_t each = format == 4 ? 24 : format == 5 ? 28 : 32;
  std::vector<uint32_t> words{uint32_t(parameters.size()), 8};
  std::string names;
  for (auto &parameter : parameters) {
    if (format != 4)
      words.push_back(parameter.stream);
    words.insert(words.end(),
                 {uint32_t(8 + each * parameters.size() + names.size()),
                  parameter.index, parameter.system_value, parameter.type,
                  parameter.reg, uint32_t(parameter.mask | parameter.rw << 8)});
    if (format == 11)
      words.push_back(parameter.precision);
    names += parameter.name;
    names += '\0';
  }
  std::vector<uint8_t> out((const uint8_t *)words.data(),
                           (const uint8_t *)(words.data() + words.size()));
  out.insert(out.end(), names.begin(), names.end());
  return out;
}

struct Blob {
  DXBCFourCC fourcc;
  std::vector<uint8_t> data;
};

// the container, its last byte the last of a readable page
struct Container {
  uint8_t *bytes;
  size_t size;
};

static Container container(const std::vector<Blob> &blobs) {
  std::vector<uint8_t> out(sizeof(DXBCHeader) +
                           blobs.size() * sizeof(uint32_t));
  std::vector<uint32_t> offsets;
  for (auto &blob : blobs) {
    offsets.push_back(out.size());
    DXBCBlobHeader header{blob.fourcc, uint32_t(blob.data.size())};
    out.insert(out.end(), (const uint8_t *)&header,
               (const uint8_t *)&header + sizeof(header));
    out.insert(out.end(), blob.data.begin(), blob.data.end());
  }
  DXBCHeader header{};
  header.DXBCHeaderFourCC = DXBC_FOURCC_NAME;
  header.Version = {DXBC_MAJOR_VERSION, DXBC_MINOR_VERSION};
  header.ContainerSizeInBytes = out.size();
  header.BlobCount = blobs.size();
  memcpy(out.data(), &header, sizeof(header));
  memcpy(out.data() + sizeof(header), offsets.data(),
         offsets.size() * sizeof(uint32_t));

  size_t page = getpagesize(), pages = (out.size() + page - 1) / page;
  auto map =
      (uint8_t *)mmap(nullptr, (pages + 1) * page, PROT_READ | PROT_WRITE,
                      MAP_PRIVATE | MAP_ANON, -1, 0);
  mprotect(map + pages * page, page, PROT_NONE);
  auto bytes = map + pages * page - out.size();
  memcpy(bytes, out.data(), out.size());
  return {bytes, out.size()};
}

int main() {
  const std::vector<Parameter> inputs{
      {0, "POSITION", 0, 0, 3, 0, 0x7, 0x7},
      {0, "TexCoord", 0, 0, 3, 1, 0x3, 0x3},
      {0, "TEXCOORD", 3, 0, 3, 2, 0xf, 0x0},
      {0, "SV_VertexID", 0, 6, 1, 3, 0x1, 0x1},
  };
  const std::vector<Parameter> outputs{
      {0, "SV_Position", 0, 1, 3, 0, 0xf, 0x0},
      {0, "TEXCOORD", 0, 0, 3, 1, 0x3, 0xc, 2},
      {0, "SV_TessFactor", 2, 11, 3, 2, 0x1, 0xe},
  };

  { // a version 4 signature: every field, the name a copy that outlives the
    // container's bytes
    auto c = container({{DXBC_InputSignature, signature(4, inputs)},
                        {DXBC_OutputSignature, signature(4, outputs)}});
    CSignatureParser parser;
    EXPECT(DXBCGetInputSignature(c.bytes, &parser) == S_OK);
    const D3D11_SIGNATURE_PARAMETER *read;
    EXPECT(parser.GetParameters(&read) == inputs.size());
    memset(c.bytes, 0xee, c.size);
    for (size_t i = 0; i < inputs.size() && i < parser.GetNumParameters();
         i++) {
      EXPECT(!strcmp(read[i].SemanticName, inputs[i].name));
      EXPECT(read[i].Stream == 0 && read[i].SemanticIndex == inputs[i].index &&
             read[i].Register == inputs[i].reg);
      EXPECT(read[i].SystemValue == inputs[i].system_value &&
             read[i].ComponentType == inputs[i].type);
      EXPECT(read[i].Mask == inputs[i].mask &&
             read[i].AlwaysReads_Mask == inputs[i].rw);
      EXPECT(read[i].MinPrecision == D3D_MIN_PRECISION_DEFAULT);
    }
    // names are found whatever their case, by index
    D3D11_SIGNATURE_PARAMETER *found = nullptr;
    EXPECT(parser.FindParameter("texcoord", 3, &found) == S_OK &&
           found == &read[2]);
    EXPECT(parser.FindParameter("TEXCOORD", 0, &found) == S_OK &&
           found == &read[1]);
    EXPECT(parser.FindParameter("TEXCOORD", 1, &found) == E_FAIL && !found);
    EXPECT(parser.FindParameter("TEXCOORE", 0, &found) == E_FAIL);
    UINT reg = ~0u;
    EXPECT(parser.FindParameterRegister("sv_vertexid", 0, &reg) == S_OK &&
           reg == 3);
    EXPECT(parser.GetSemanticNameCharSum(1) ==
           parser.GetSemanticNameCharSum(2));
    EXPECT(parser.GetSemanticNameCharSum(0) !=
           parser.GetSemanticNameCharSum(1));
    EXPECT(parser.GetSemanticNameCharSum(4) == 0);
    parser.ClearAlwaysReadsNeverWritesMask();
    EXPECT(read[0].AlwaysReads_Mask == 0);
  }

  { // the 11.1 blob of a stage is taken before its version 4 one; a
    // tessellation factor is named by its index
    auto c = container({{DXBC_OutputSignature, signature(4, inputs)},
                        {DXBC_OutputSignature11_1, signature(11, outputs)},
                        {DXBC_PatchConstantSignature, signature(4, outputs)}});
    CSignatureParser parser;
    EXPECT(DXBCGetOutputSignature(c.bytes, &parser) == S_OK);
    const D3D11_SIGNATURE_PARAMETER *read;
    EXPECT(parser.GetParameters(&read) == outputs.size());
    if (parser.GetNumParameters() == outputs.size()) {
      EXPECT(!strcmp(read[1].SemanticName, "TEXCOORD") &&
             read[1].MinPrecision == 2 && read[1].NeverWrites_Mask == 0xc);
      EXPECT(read[0].SystemValue == D3D10_SB_NAME_POSITION);
      EXPECT(read[2].SystemValue ==
             D3D11_SB_NAME_FINAL_QUAD_U_EQ_1_EDGE_TESSFACTOR);
    }
    EXPECT(DXBCGetInputSignature(c.bytes, &parser) == E_FAIL);
    // the same parser read into again
    EXPECT(DXBCGetPatchConstantSignature(c.bytes, &parser) == S_OK &&
           parser.GetNumParameters() == outputs.size());
    EXPECT(parser.GetParameters(&read) &&
           read[1].MinPrecision == D3D_MIN_PRECISION_DEFAULT);

    // what a later stage takes of this one's outputs
    CSignatureParser takes, more;
    auto fewer = container(
        {{DXBC_InputSignature, signature(4, {outputs[0], outputs[1]})}});
    auto other = container(
        {{DXBC_InputSignature,
          signature(4, {outputs[0], {0, "COLOR", 0, 0, 3, 1, 0x3, 0}})}});
    EXPECT(DXBCGetInputSignature(fewer.bytes, &takes) == S_OK &&
           parser.CanOutputTo(&takes));
    EXPECT(DXBCGetInputSignature(other.bytes, &more) == S_OK &&
           !parser.CanOutputTo(&more));
    EXPECT(!takes.CanOutputTo(&parser));
  }

  { // a geometry shader's outputs by stream: each stream's parameters, with
    // registers that start over
    const std::vector<Parameter> streams{
        {0, "SV_Position", 0, 1, 3, 0, 0xf, 0},
        {0, "COLOR", 0, 0, 3, 1, 0xf, 0},
        {2, "NORMAL", 0, 0, 3, 0, 0x7, 0x8},
        {3, "DEPTH", 0, 0, 3, 0, 0x1, 0xe},
        {3, "DEPTH", 1, 0, 3, 0, 0x2, 0xd},
    };
    for (int format : {5, 11}) {
      auto c = container(
          {{format == 5 ? DXBC_OutputSignature5 : DXBC_OutputSignature11_1,
            signature(format, streams)}});
      CSignatureParser5 parser;
      EXPECT(DXBCGetOutputSignature(c.bytes, &parser) == S_OK);
      EXPECT(parser.NumStreams() == 4 && parser.GetTotalParameters() == 5 &&
             parser.RasterizedStream() == 0);
      const unsigned counts[4] = {2, 0, 1, 2}, first[4] = {0, 0, 2, 3};
      for (unsigned stream = 0; stream < 4; stream++) {
        const D3D11_SIGNATURE_PARAMETER *read = nullptr;
        unsigned count = parser.Signature(stream)->GetParameters(&read);
        EXPECT(count == counts[stream]);
        for (unsigned i = 0; i < count; i++)
          EXPECT(
              read[i].Stream == stream &&
              !strcmp(read[i].SemanticName, streams[first[stream] + i].name));
      }
      EXPECT(parser.RastSignature() == parser.Signature(0));
      // as one signature the registers are out of order
      CSignatureParser whole;
      EXPECT(DXBCGetOutputSignature(c.bytes, &whole) == E_FAIL &&
             whole.GetNumParameters() == 0);
    }
    // a signature without streams is stream 0's, also an empty one
    for (auto &plain : {outputs, std::vector<Parameter>{}}) {
      auto c = container({{DXBC_OutputSignature, signature(4, plain)}});
      CSignatureParser5 parser;
      EXPECT(DXBCGetOutputSignature(c.bytes, &parser) == S_OK);
      EXPECT(parser.NumStreams() == 1 &&
             parser.GetTotalParameters() == plain.size());
      EXPECT(parser.Signature(0)->GetNumParameters() == plain.size());
    }
  }

  { // refused: what a blob says of itself that is not so. the reads end at the
    // container's last byte
    auto broken = [&](int format, auto change) {
      auto blob = signature(format, format == 4 ? inputs : outputs);
      change(blob);
      auto c = container(
          {{format == 4 ? DXBC_InputSignature : DXBC_InputSignature11_1,
            blob}});
      CSignatureParser parser;
      return DXBCGetInputSignature(c.bytes, &parser) != S_OK &&
             parser.GetNumParameters() == 0;
    };
    auto word = [](std::vector<uint8_t> &blob, size_t at, uint32_t value) {
      memcpy(blob.data() + at, &value, 4);
    };
    for (int format : {4, 11}) {
      size_t name = format == 4 ? 8 : 12, reg = name + 16;
      EXPECT(!broken(format, [&](auto &blob) {}));
      EXPECT(broken(format, [&](auto &blob) { word(blob, 0, 1000); }));
      EXPECT(broken(format, [&](auto &blob) { word(blob, 0, 0x80000000u); }));
      EXPECT(broken(format, [&](auto &blob) {
        word(blob, 4, uint32_t(blob.size()) - 16);
      }));
      EXPECT(broken(format, [&](auto &blob) { word(blob, 4, 0xfffffff0u); }));
      EXPECT(broken(format, [&](auto &blob) {
        word(blob, name, uint32_t(blob.size()));
      }));
      EXPECT(
          broken(format, [&](auto &blob) { word(blob, name, 0xffffffffu); }));
      EXPECT(broken(format, [&](auto &blob) { blob.back() = 'X'; }));
      EXPECT(broken(format, [&](auto &blob) { word(blob, reg, 9); }));
      EXPECT(broken(format, [&](auto &blob) { blob.resize(7); }));
    }
    // and of a container: a blob past its end, an index past its end
    auto c = container({{DXBC_InputSignature, signature(4, inputs)}});
    CDXBCParser parser;
    EXPECT(parser.ReadDXBC(c.bytes, c.size) == S_OK &&
           parser.GetBlobCount() == 1);
    EXPECT(parser.FindNextMatchingBlob(DXBC_InputSignature) == 0 &&
           parser.GetBlobSize(0) == c.size - 44);
    EXPECT(CDXBCParser().ReadDXBC(c.bytes, c.size - 1) == E_FAIL);
    uint32_t value = c.size;
    memcpy(c.bytes + 40, &value, 4);
    EXPECT(CDXBCParser().ReadDXBC(c.bytes, c.size) == E_FAIL);
    value = c.size - 44;
    memcpy(c.bytes + 40, &value, 4);
    value = 0x40000000;
    memcpy(c.bytes + 28, &value, 4);
    EXPECT(CDXBCParser().ReadDXBC(c.bytes, c.size) == E_FAIL);
  }

  printf(failures ? "failed: %d wrong results\n" : "passed: 0 wrong results\n",
         failures);
  return failures != 0;
}
