#!/usr/bin/env bash
# The full browser engine for the PC image (OFFEN-PLAN 2.5c, docs/archiv/integration/wpe-engine.md "PC"): from a finished
# Buildroot run of tools/ultar-web-br (ultar_x86_64_defconfig) builds the engine host external/wpe-host for x86_64
# against its sysroot, the sound output ultaraudiosink, the rules of the tracking protection and packs the bundle
# with tools/release/web-bundle.sh --arch x86_64.
#
# Usage: FILTER_LISTS="easylist.txt easyprivacy.txt" tools/release/web-pc.sh BUILDROOT_OUT [OUT]
#   BUILDROOT_OUT  e.g. ~/ultar-web-build/out-x86_64 (target/, host/, staging)
#   OUT            result folder (default out/web-x86_64): ultar-web-bundle-x86_64.tar.zst, CHECK.txt
#   FILTER_LISTS   the lists of ads and trackers, fetched just before from https://easylist.to/easylist/easylist.txt
#                  and …/easyprivacy.txt. Without them the script ends: until 25.12.2026 it then made a bundle whose
#                  browser blocked nothing, and one was shipped. OHNE_FILTER=1 makes such a bundle on purpose.
# Into the image: tools/vm/make-vmware.sh WEB_BUNDLE=<OUT>/ultar-web-bundle-x86_64.tar.zst
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
if [ -z "${FILTER_LISTS:-}" ] && [ "${OHNE_FILTER:-}" != 1 ]; then
  echo "web-pc: FILTER_LISTS names no list: the browser would block neither ads nor trackers (OHNE_FILTER=1: so on purpose)" >&2
  exit 2
fi
head_of() { sed -n "1,30s/^! $2: *//p" "$1" | tr -d '\r' | head -1; } # <list> <field of its head>
for list in ${FILTER_LISTS:-}; do
  [ -n "$(head_of "$list" Title)" ] && [ -n "$(head_of "$list" Version)" ] && [ -n "$(head_of "$list" 'Last modified')" ] \
    || { echo "web-pc: $list is no filter list with title, version and date in its head" >&2; exit 2; }
done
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
  # (without the browser's own features: the translator needs neither Tor nor the bus, whose build takes minutes)
  (cd "$here" && cargo build -q --release --locked -p ultar-web --no-default-features --bin ultar-web-filter)
  # shellcheck disable=SC2086
  said=$("$here/target/release/ultar-web-filter" "$work/filter.json" $FILTER_LISTS); echo "$said"
  rules=${said#rules=}; rules=${rules%% *}
  [ "$rules" -ge 10000 ] || { echo "web-pc: only $rules rules, these are not the whole lists" >&2; exit 1; }
  { # what the licence of the lists asks for: who made them, which licence, what was changed, where the original is
    echo "EasyList and EasyPrivacy, the lists behind the tracking protection of the Ultar Browser"
    echo "by the EasyList authors, https://easylist.to/"
    echo
    echo "Licence: GPL-3.0-or-later OR CC-BY-SA-3.0-or-later (https://easylist.to/pages/licence.html)."
    echo "GPL-3.txt beside this file is the text of the first, https://creativecommons.org/licenses/by-sa/3.0/ of the second."
    echo
    echo "Changed for Ultar OS: ultar-web-filter translates the lists into rules of WebKit and leaves out what WebKit cannot"
    echo "express. The result (share/ultar-web/filter.json) and what WebKit makes of it (filter.json.store) stand under the same"
    echo "licence."
    echo
    for list in $FILTER_LISTS; do
      echo "$(head_of "$list" Title) $(head_of "$list" Version), $(head_of "$list" 'Last modified')"
      echo "  https://github.com/easylist/easylist, commit $(head_of "$list" Commit)"
      echo "  sha256 $(sha256sum "$list" | cut -d' ' -f1)"
    done
    echo "$said"
  } > "$work/filter.txt"
  filter=(--filter "$work/filter.json" --filter-notice "$work/filter.txt")
fi

echo "== bundle"
tar --zstd -cf "$work/runtime.tar.zst" -C "$BR/target" .
bash "$here/tools/release/web-bundle.sh" --arch x86_64 --runtime "$work/runtime.tar.zst" --engine "$eng" "${filter[@]}" --out "$OUT"
