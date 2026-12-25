#!/usr/bin/env bash
# The full browser engine for the PC image (OFFEN-PLAN 2.5c, docs/archiv/integration/wpe-engine.md "PC"): from a finished
# Buildroot run of tools/ultar-web-br (ultar_x86_64_defconfig) builds the engine host external/wpe-host for x86_64
# against its sysroot, the sound output ultaraudiosink, the tracking filter (if the lists can be fetched) and packs
# the bundle with tools/release/web-bundle.sh --arch x86_64.
#
# Usage: tools/release/web-pc.sh BUILDROOT_OUT [OUT]
#   BUILDROOT_OUT  e.g. ~/ultar-web-build/out-x86_64 (target/, host/, staging)
#   OUT            result folder (default out/web-x86_64): ultar-web-bundle-x86_64.tar.zst, CHECK.txt
# Into the image: tools/vm/make-vmware.sh WEB_BUNDLE=<OUT>/ultar-web-bundle-x86_64.tar.zst
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
BR=$(cd "${1:?Buildroot output (out-x86_64)}" && pwd)
OUT=${2:-$here/out/web-x86_64}
HOSTBIN=$BR/host/bin
CC=$(ls "$HOSTBIN"/x86_64-buildroot-linux-gnu-gcc 2>/dev/null | head -1)
[ -x "$CC" ] || { echo "web-pc: no x86_64 Buildroot compiler in $HOSTBIN" >&2; exit 1; }
SYSROOT=$("$CC" -print-sysroot)
export PKG_CONFIG="$HOSTBIN/pkg-config"
"$PKG_CONFIG" --modversion wpe-webkit-2.0 wpe-platform-2.0 >/dev/null
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
eng=$work/engine; mkdir -p "$eng/libexec" "$eng/lib/gstreamer-1.0"

echo "== engine host (x86_64, Buildroot's glibc)"
TARGET=x86_64-unknown-linux-gnu
# with --target the flags reach only the host program, not the build scripts (they run here, with this machine's C library)
export CC_x86_64_unknown_linux_gnu="$CC" CXX_x86_64_unknown_linux_gnu="${CC%gcc}g++"
# the linker is the compiler behind Buildroot's wrapper: the wrapper refuses rustc's own library path (/usr/lib/rust-*,
# "unsafe header/library path"), the sysroot is given explicitly
LINK=$CC; [ -x "$CC.br_real" ] && LINK=$CC.br_real
export RUSTFLAGS="-C linker=$LINK -C link-arg=--sysroot=$SYSROOT"
(cd "$here/external/wpe-host" && cargo build --release --locked --features wpe --target "$TARGET" --bin ultar-web-engine)
unset RUSTFLAGS
install -m 0755 "$here/external/wpe-host/target/$TARGET/release/ultar-web-engine" "$eng/libexec/ultar-web-engine"

echo "== sound output ultaraudiosink"
"$CC" -Wall -Wextra -O2 -shared -fPIC -o "$eng/lib/gstreamer-1.0/libgstultaraudio.so" \
  "$here/system/hal/ultar-hal-wpe/gst/ultaraudiosink.c" $("$PKG_CONFIG" --cflags --libs gstreamer-base-1.0)

filter=()
if [ -n "${FILTER_LISTS:-}" ]; then
  echo "== tracking filter from $FILTER_LISTS"
  (cd "$here" && cargo build -q --release -p ultar-web --bin ultar-web-filter)
  # shellcheck disable=SC2086
  "$here/target/release/ultar-web-filter" "$work/filter.json" $FILTER_LISTS
  filter=(--filter "$work/filter.json")
fi

echo "== bundle"
tar --zstd -cf "$work/runtime.tar.zst" -C "$BR/target" .
bash "$here/tools/release/web-bundle.sh" --arch x86_64 --runtime "$work/runtime.tar.zst" --engine "$eng" "${filter[@]}" --out "$OUT"
