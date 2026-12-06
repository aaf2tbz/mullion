dxbc_parser_src = files([
  'DXBCUtils.cpp',
  'BlobContainer.cpp',
  'ShaderBinary.cpp',
])

dxbc_parser_args = [
  '-Wno-extern-c-compat',
  '-Wno-unknown-pragmas',
]

# the container and its signatures are read in Rust (rust/dxbc, mullion_dxbc.h). A Windows module of a cross build has
# no Rust of its own: it calls winemetal.dll's, which every one of them links. The Mac side and the native build link
# the functions themselves.
dxbc_parser_pe_args = mullion_crossbuild ? [ '-DMULLION_DXBC_THROUGH_WINEMETAL' ] : []

dxbc_parser_lib = static_library('DXBCParser', dxbc_parser_src,
  include_directories : [ mullion_include_path, rust_inc ],
  cpp_args            : [ dxbc_parser_args, dxbc_parser_pe_args ],
)

dxbc_parser_dep = declare_dependency(
  link_with           : [ dxbc_parser_lib ],
  include_directories : [ mullion_include_path ],
)

if mullion_crossbuild and get_option('build_airconv_for_windows')

# the converter as a Windows program links no winemetal.dll: the Windows side's Rust is linked into it
dxbc_parser_direct_lib = static_library('DXBCParserDirect', dxbc_parser_src,
  include_directories : [ mullion_include_path, rust_inc ],
  cpp_args            : [ dxbc_parser_args ],
)

dxbc_parser_direct_dep = declare_dependency(
  link_with           : [ dxbc_parser_direct_lib ],
  include_directories : [ mullion_include_path ],
)

endif

if not mullion_crossbuild

# Native: mullion_include_path already contains the native headers, so a separate
# DXBCParserNative would be a byte-identical second copy of every symbol —
# which collides once both consumers link into one dylib.
dxbc_parser_native_lib = dxbc_parser_lib
dxbc_parser_native_dep = dxbc_parser_dep

elif cpu_family == 'x86_64' or cpu_family == 'aarch64'

dxbc_parser_native_lib = static_library('DXBCParserNative', dxbc_parser_src,
  include_directories : [ mullion_native_include_path, rust_inc ],
  cpp_args            : [ dxbc_parser_args ],
  native              : mullion_crossbuild,
)

dxbc_parser_native_dep = declare_dependency(
  link_with           : [ dxbc_parser_native_lib ],
  include_directories : [ mullion_native_include_path ],
)

endif
