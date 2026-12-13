#!/usr/bin/env bash
# Builds the NPU variants of the services ultar-voiced and ultar-ocrd: scripts/build-npu-dienste.sh [out/npu]
#
# The services in the image are static (crt-static) and cannot load the Level Zero loader. These builds
# are NOT static: they start with the loader of the package `grafik-laufzeit`
# (/pkg/grafik-laufzeit/lib/ld-linux-x86-64.so.2) and find the C library there; the NPU HAL loads
# /pkg/npu-laufzeit/lib/libze_loader.so.1 and its NPU driver at run time. They go to /usr/lib/ultar/npu of
# the image (tools/vm/make-vmware.sh, NPU_DIR); the static service hands over to its build where both
# packages are installed (system/hal/ultar-hal-npu/src/handover.rs).
# The build machine's C library must not be newer than the package's (glibc 2.44).
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=${1:-$ROOT/out/npu}; mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
T=x86_64-unknown-linux-gnu
RT=/pkg/grafik-laufzeit/lib
cd "$ROOT"
RUSTFLAGS="-C target-cpu=${X86_LEVEL:-x86-64-v3} -C link-arg=-Wl,--dynamic-linker=$RT/ld-linux-x86-64.so.2 -C link-arg=-Wl,-rpath,/usr/lib/ultar/npu:$RT" \
  cargo build --release -p ultar-voiced -p ultar-ocr --bin ultar-voiced --bin ultar-ocrd --target "$T"
for p in ultar-voiced ultar-ocrd; do
  install -m755 "${CARGO_TARGET_DIR:-target}/$T/release/$p" "$OUT/$p"
done
# the package brings no libgcc_s (its own programs link it statically); Rust's runtime wants it
GCC_S=$(${CC:-cc} -print-file-name=libgcc_s.so.1)
install -m644 "$GCC_S" "$OUT/libgcc_s.so.1"
# the build may only ask for what the package and this folder hold
for p in ultar-voiced ultar-ocrd; do
  need=$(readelf -d "$OUT/$p" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | tr '\n' ' ')
  for lib in $need; do
    [ -e "$RT/$lib" ] || [ -e "$OUT/$lib" ] || [ ! -d "$RT" ] || { echo "$p needs $lib, neither in $RT nor in $OUT" >&2; exit 1; }
  done
done
echo "$OUT: $(ls "$OUT" | tr '\n' ' ')"

