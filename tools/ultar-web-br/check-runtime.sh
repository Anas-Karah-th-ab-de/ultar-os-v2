#!/bin/bash
# Checks a Buildroot output of the browser runtime for the TV box:
#   tools/ultar-web-br/check-runtime.sh <buildroot output>
# The programs are ARMv7 with hard float and Thumb-2, the C library accepts the kernel 3.10 of the box (its ABI
# note; a library built against newer headers ends with "kernel too old" there), the engine library finds every
# library it needs inside the runtime, and the media plug-ins that decode H.264 and AAC are there. Needs qemu-arm.
set -euo pipefail
O=${1:?Buildroot output}
T=$O/target
fail() { echo "check-runtime: $*" >&2; exit 1; }
lib=$(ls "$T"/usr/lib/libWPEWebKit-2.0.so.*.*.* 2>/dev/null | head -1)
[ -n "$lib" ] || fail "no libWPEWebKit-2.0 in $T/usr/lib"
ls "$T"/usr/lib/libWPEPlatform-2.0.so* >/dev/null 2>&1 || fail "no libWPEPlatform-2.0"
file -L "$lib" | grep -q 'ELF 32-bit LSB shared object, ARM, EABI5' || fail "$(file -L "$lib")"
attrs=$(readelf -A "$lib")
grep -q 'Tag_CPU_arch: v7' <<<"$attrs" || fail "not ARMv7"
grep -q 'Tag_THUMB_ISA_use: Thumb-2' <<<"$attrs" || fail "no Thumb-2 (JavaScript would run without its compiler)"
grep -q 'Tag_ABI_VFP_args: VFP registers' <<<"$attrs" || fail "not hard float"
libc=$(ls "$T"/lib/libc.so.6)
abi=$(readelf -n "$libc" | sed -n 's/.*OS: Linux, ABI: \([0-9.]*\).*/\1/p')
[ "$abi" = "3.10.0" ] || fail "libc wants kernel $abi, the box has 3.10"
loader=$(ls "$T"/lib/ld-linux-armhf.so.3)
run() { qemu-arm -L "$T" "$loader" --library-path "$T/lib:$T/usr/lib" "$@"; }
missing=$(run --list "$lib" | grep 'not found' || true)
[ -z "$missing" ] || fail "libraries missing: $missing"
for process in WPEWebProcess WPENetworkProcess; do
  ls "$T"/usr/libexec/wpe-webkit-2.0/$process >/dev/null 2>&1 || fail "no $process"
done
export GST_PLUGIN_SYSTEM_PATH_1_0=$T/usr/lib/gstreamer-1.0 GST_REGISTRY_1_0=$O/gst-registry.bin GST_REGISTRY_FORK=no
inspect=$T/usr/bin/gst-inspect-1.0
[ -x "$inspect" ] || fail "no gst-inspect-1.0"
for element in avdec_h264 avdec_aac qtdemux hlsdemux dashdemux matroskademux vp8dec opusdec; do
  run "$inspect" --exists "$element" || fail "media element $element is missing"
done
size=$(du -sm "$T" | cut -f1)
echo "check-runtime: ok – $(basename "$lib"), libc for kernel $abi, runtime $size MB"
