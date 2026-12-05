#!/bin/sh
# cargo-build.sh <manifest> <target triple> <cargo target dir> <output .a>: builds the store's static library for
# winemetal.so (meson's custom_target), for the oldest macOS Mullion runs on (meson.build's macos_min)
set -e
manifest=$1 triple=$2 target_dir=$3 output=$4
MACOSX_DEPLOYMENT_TARGET=15.0 "${CARGO:-cargo}" build --release --locked --quiet \
  --manifest-path "$manifest" --target "$triple" --target-dir "$target_dir"
cp "$target_dir/$triple/release/libmullion_shader_cache.a" "$output"
