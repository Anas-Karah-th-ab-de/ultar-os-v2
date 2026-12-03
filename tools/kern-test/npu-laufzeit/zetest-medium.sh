#!/usr/bin/env bash
# Builds the extra content of the NPU test medium for ZETEST (stage N4): Intel's user-space NPU
# driver and the Level Zero loader (unpacked packages below $1/x), the C library of this machine,
# the test program, and ultar/testprogramm that starts it. Output directory: $2.
# Usage: zetest-medium.sh <dir with x/usr/lib/x86_64-linux-gnu> <out dir>;  then
#   EXTRA=<out dir> BINS=<dir with acceltest> npu-passthrough.sh <ultar-kern.efi>
set -euo pipefail
SRC="${1:?unpacked packages}"; OUT="${2:?output directory}"
HERE="$(cd "$(dirname "$0")" && pwd)"
L="$SRC/x/usr/lib/x86_64-linux-gnu"
[ -e "$L/libze_intel_npu.so.1" ] || { echo "no libze_intel_npu.so.1 below $L"; exit 1; }
rm -rf "$OUT"; mkdir -p "$OUT/npu" "$OUT/ultar"
cp -L "$L/libze_intel_npu.so.1" "$L/libze_loader.so.1" "$OUT/npu/"
S=/lib/x86_64-linux-gnu
cp -L /lib64/ld-linux-x86-64.so.2 $S/libc.so.6 $S/libm.so.6 $S/libstdc++.so.6 $S/libgcc_s.so.1 "$OUT/npu/"
gcc -O2 -Wall -o "$OUT/npu/zetest" "$HERE/zetest.c" -L"$OUT/npu" -l:libze_loader.so.1 -Wl,-rpath-link,"$OUT/npu"
# the test medium is the root of the kernel's file tree (no other root there)
D=/npu
printf '%s\n' "$D/ld-linux-x86-64.so.2 --library-path $D $D/zetest" "ZE_ENABLE_ALT_DRIVERS=$D/libze_intel_npu.so.1" "ZE_INTEL_NPU_LOGLEVEL=INFO" "HOME=/tmp" > "$OUT/ultar/testprogramm"
du -sh "$OUT" | cut -f1; ls "$OUT/npu"
