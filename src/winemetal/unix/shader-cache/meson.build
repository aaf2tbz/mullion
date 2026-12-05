# the store of converted shaders (cache.c's CacheReader and CacheWriter), in Rust: built by cargo for the Mac side's
# architecture (meson.build's native_compiler_arch). Both winemetal.so (a cross build) and nativemetal use it
cargo = find_program('cargo')
shader_cache_lib = custom_target('mullion_shader_cache',
  output              : 'libmullion_shader_cache.a',
  command             : [ files('cargo-build.sh'),
                          files('Cargo.toml'),
                          native_compiler_arch == 'arm64' ? 'aarch64-apple-darwin' : 'x86_64-apple-darwin',
                          meson.current_build_dir() / 'cargo', '@OUTPUT@' ],
  env                 : { 'CARGO' : cargo.full_path() },
  # cargo knows what changed
  build_always_stale  : true,
  console             : true,
)
shader_cache_inc = include_directories('include')
