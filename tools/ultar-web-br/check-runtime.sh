#!/bin/bash
# Checks a Buildroot output of the browser runtime for the TV box:
#   tools/ultar-web-br/check-runtime.sh <buildroot output>
# The programs are ARMv7 with hard float and Thumb-2, the C library accepts the kernel 3.10 of the box (its ABI
# note; a library built against newer headers ends with "kernel too old" there), the engine library finds every
# library it needs inside the runtime, and the media plug-ins that decode H.264 and AAC are there. Needs qemu-arm.
set -euo pipefail
O=${1:?Buildroot output}
T=$O/target
# a build takes hours: every finding is named in one run, the script fails at its end
bad=0
fail() { echo "check-runtime: $*" >&2; bad=1; }
lib=$(ls "$T"/usr/lib/libWPEWebKit-2.0.so.*.*.* 2>/dev/null | head -1)
[ -n "$lib" ] || { fail "no libWPEWebKit-2.0 in $T/usr/lib"; exit 1; }
# WPEPlatform (displays, views, buffers: what the engine host implements) has no library of its own in this
# WebKit: it is built into the engine library, and its pkg-config file in the SDK names that library
syms=$(readelf -W --dyn-syms "$lib")
grep -qE ' wpe_display_get_type(@|$)' <<<"$syms" || fail "the engine library does not export WPEPlatform (wpe_display_get_type)"
grep -q -- '-lWPEWebKit-2.0' "$O/staging/usr/lib/pkgconfig/wpe-platform-2.0.pc" || fail "no wpe-platform-2.0.pc for the engine library in the SDK"
kind=$(file -b -L "$lib")
grep -q 'ELF 32-bit LSB shared object, ARM, EABI5' <<<"$kind" || fail "the engine library is: $kind"
attrs=$(readelf -A "$lib")
grep -q 'Tag_CPU_arch: v7' <<<"$attrs" || fail "not ARMv7"
grep -q 'Tag_THUMB_ISA_use: Thumb-2' <<<"$attrs" || fail "no Thumb-2 (JavaScript would run without its compiler)"
grep -q 'Tag_ABI_VFP_args: VFP registers' <<<"$attrs" || fail "not hard float"
libc=$T/lib/libc.so.6
loader=$T/lib/ld-linux-armhf.so.3
[ -e "$libc" ] && [ -e "$loader" ] || { fail "no C library or no loader in $T/lib"; exit 1; }
abi=$(readelf -n "$libc" | sed -n 's/.*OS: Linux, ABI: \([0-9.]*\).*/\1/p')
[ "$abi" = "3.10.0" ] || fail "libc wants kernel '$abi', the box has 3.10"
run() { qemu-arm -L "$T" "$loader" --library-path "$T/lib:$T/usr/lib" "$@"; }
needed=$(run --list "$lib" 2>&1 || true)
[ -n "$needed" ] || fail "the loader lists nothing for the engine library"
missing=$(grep 'not found' <<<"$needed" || true)
[ -z "$missing" ] || fail "libraries missing: $missing"
for process in WPEWebProcess WPENetworkProcess; do
  ls "$T"/usr/libexec/wpe-webkit-2.0/$process >/dev/null 2>&1 || fail "no $process"
done
export GST_PLUGIN_SYSTEM_PATH_1_0=$T/usr/lib/gstreamer-1.0 GST_REGISTRY_1_0=$O/gst-registry.bin GST_REGISTRY_FORK=no
inspect=$T/usr/bin/gst-inspect-1.0
[ -x "$inspect" ] || { fail "no gst-inspect-1.0"; exit 1; }
for element in avdec_h264 avdec_aac qtdemux hlsdemux dashdemux matroskademux vp8dec opusdec; do
  run "$inspect" --exists "$element" || fail "media element $element is missing"
done
# wanted for streams as the big video sites send them (AAC and Opus in pieces, MPEG-TS in HLS, the playback rate);
# a missing one is named, it does not fail the build
for element in aacparse mpegaudioparse opusparse tsdemux scaletempo; do
  run "$inspect" --exists "$element" || echo "check-runtime: note – media element $element is missing"
done
size=$(du -sm "$T" | cut -f1)
echo "check-runtime: $(basename "$lib") ($kind), libc for kernel $abi, runtime $size MB"
[ "$bad" = 0 ] || { echo "check-runtime: findings above" >&2; exit 1; }
echo "check-runtime: ok"
