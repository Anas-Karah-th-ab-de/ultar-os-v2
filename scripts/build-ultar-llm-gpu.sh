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
# spirv-headers and glslc 2026.4 or newer (the recipe `llama` names the sources). An older glslc knows
# neither GL_EXT_integer_dot_product nor GL_EXT_bfloat16: the build then reads prompts at half the speed
# and a 35B MoE model hangs on the Arc 140T (docs/archiv/WERKSTATT-PLAN.md, section 7).
# Its C library must not be newer than the package's (glibc 2.44).
# LLM_GPU_FEATURES=infer (the release, OFFEN-PLAN 5.1d): the own compute path ultar-infer on the graphics unit
# (Vulkan, MTP; Qwen3.5/3.6 and Qwen4 MoE) beside llama.cpp on the processor – needs only glslc (shaderc 2023.8
# is enough for its kernels), no Vulkan SDK and no newer glslc for llama.cpp's Vulkan backend.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=${1:-$ROOT/out/llm-gpu}; mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
T=x86_64-unknown-linux-gnu
RT=/pkg/grafik-laufzeit/lib
cd "$ROOT"
RUSTFLAGS="-C target-cpu=${X86_LEVEL:-x86-64-v3} -C link-arg=-Wl,--dynamic-linker=$RT/ld-linux-x86-64.so.2 -C link-arg=-Wl,-rpath,/usr/lib/ultar/llm-gpu:$RT" \
  cargo build --release -p ultar-llm --features "${LLM_GPU_FEATURES:-gpu-vulkan}" --target "$T"
install -m755 "${CARGO_TARGET_DIR:-target}/$T/release/ultar-llm" "$OUT/ultar-llm"
# the package brings no libgcc_s (its own programs link it statically); Rust's runtime wants it
GCC_S=$(${CC:-cc} -print-file-name=libgcc_s.so.1)
install -m644 "$GCC_S" "$OUT/libgcc_s.so.1"
echo "$OUT: $(ls "$OUT" | tr '\n' ' ')"
