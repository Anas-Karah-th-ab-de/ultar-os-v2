#!/usr/bin/env bash
# Builds ultar-llm for the graphics unit (Vulkan) of an Ultar PC: scripts/build-ultar-llm-gpu.sh [out/llm-gpu]
#
# The result is NOT static: it starts with the loader of the package `grafik-laufzeit`
# (/pkg/grafik-laufzeit/lib/ld-linux-x86-64.so.2) and finds the C library, the Vulkan loader and Mesa
# there (tools/ultar-paketbau/pakete/grafik-laufzeit). It goes to /usr/lib/ultar/llm-gpu of the image
# (tools/vm/make-vmware.sh, LLM_GPU_DIR); the static ultar-llm hands over to it where the package is
# installed (system/services/ultar-llm/src/gpubuild.rs).
#
# The build machine needs: cmake, a C++ compiler, the Vulkan headers and loader (libvulkan-dev),
# spirv-headers and glslc. Its C library must not be newer than the package's (glibc 2.44).
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=${1:-$ROOT/out/llm-gpu}; mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
T=x86_64-unknown-linux-gnu
RT=/pkg/grafik-laufzeit/lib
cd "$ROOT"
RUSTFLAGS="-C target-cpu=${X86_LEVEL:-x86-64-v3} -C link-arg=-Wl,--dynamic-linker=$RT/ld-linux-x86-64.so.2 -C link-arg=-Wl,-rpath,/usr/lib/ultar/llm-gpu:$RT" \
  cargo build --release -p ultar-llm --features gpu-vulkan --target "$T"
install -m755 "${CARGO_TARGET_DIR:-target}/$T/release/ultar-llm" "$OUT/ultar-llm"
# the package brings no libgcc_s (its own programs link it statically); Rust's runtime wants it
GCC_S=$(${CC:-cc} -print-file-name=libgcc_s.so.1)
install -m644 "$GCC_S" "$OUT/libgcc_s.so.1"
echo "$OUT: $(ls "$OUT" | tr '\n' ' ')"
