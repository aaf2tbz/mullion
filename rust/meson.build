# Mullion's Rust (docs/RUST.md), built by cargo into one static library per image:
#   mullion_unix_rs  the Mac side's, for winemetal.so (a cross build) or the native build
#   mullion_pe_rs    the Windows side's, for winemetal.dll: one library, or one per half of an ARM64X build
cargo = find_program('cargo')
rust_inc = include_directories('include')
rust_cargo_dir = meson.current_build_dir() / 'cargo'

mullion_unix_rs = custom_target('mullion_unix_rs',
  output              : 'libmullion_unix.a',
  command             : [ files('cargo-build.sh'), files('Cargo.toml'), 'mullion-unix',
                          native_compiler_arch == 'arm64' ? 'aarch64-apple-darwin' : 'x86_64-apple-darwin',
                          rust_cargo_dir, '@OUTPUT@',
                          # the native build has no winemetal.dll: the Windows side's Rust is linked with the Mac's
                          mullion_crossbuild ? '' : 'windows-side' ],
  env                 : { 'CARGO' : cargo.full_path() },
  # cargo knows what changed
  build_always_stale  : true,
  console             : true,
)

mullion_pe_rs = []
mullion_pe_rs_stubs = files('pe/toolchain_stubs.c')
# what Rust's standard library needs of the system, from rustc --print native-static-libs
mullion_pe_rs_link_args = [ '-lkernel32', '-lntdll', '-luserenv', '-lws2_32', '-ldbghelp' ]
if mullion_crossbuild
  if cpu_family == 'x86_64'
    rust_pe_triples = [ 'x86_64-pc-windows-gnu' ]
  elif cpu_family == 'x86'
    rust_pe_triples = [ 'i686-pc-windows-gnu' ]
  else
    # ARM64X: the ARM64EC half, which Rust has only for Microsoft's toolchain (rust/pe/toolchain_stubs.c gives what
    # MinGW lacks of it), and the arm64 half
    rust_pe_triples = [ 'arm64ec-pc-windows-msvc', 'aarch64-pc-windows-gnullvm' ]
    mullion_pe_rs_link_args += [ '-lunwind' ]
  endif
  foreach triple : rust_pe_triples
    mullion_pe_rs += custom_target('mullion_pe_rs_' + triple,
      output              : 'libmullion_pe.' + triple + '.a',
      command             : [ files('cargo-build.sh'), files('Cargo.toml'), 'mullion-pe', triple,
                              rust_cargo_dir, '@OUTPUT@' ],
      env                 : { 'CARGO' : cargo.full_path() },
      build_always_stale  : true,
      console             : true,
    )
  endforeach
endif
