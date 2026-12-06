#!/bin/sh
# cargo-build.sh <workspace Cargo.toml> <package> <target triple> <cargo target dir> <output> [features]: builds one
# of the workspace's static libraries for meson (rust/meson.build) and copies it to <output>. Apple targets are built for
# the oldest macOS Mullion runs on (meson.build's macos_min).
set -e
manifest=$1 package=$2 triple=$3 target_dir=$4 output=$5 features=$6
# meson gives paths from its build directory, and rustup reads rust-toolchain.toml from the working directory
absolute() { case "$1" in /*) echo "$1" ;; *) echo "$PWD/$1" ;; esac; }
manifest=$(absolute "$manifest") target_dir=$(absolute "$target_dir") output=$(absolute "$output")
cd "$(dirname "$manifest")"
case "$triple" in *-apple-*) export MACOSX_DEPLOYMENT_TARGET=15.0 ;; esac
"${CARGO:-cargo}" build --release --locked --quiet \
  --manifest-path "$manifest" --package "$package" --target "$triple" --target-dir "$target_dir" \
  ${features:+--features "$features"}
name=$(echo "$package" | tr - _)
case "$triple" in
  *-msvc) built="$target_dir/$triple/release/$name.lib" ;;
  *) built="$target_dir/$triple/release/lib$name.a" ;;
esac
cp "$built" "$output"
