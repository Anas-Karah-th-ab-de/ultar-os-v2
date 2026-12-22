#!/usr/bin/env bash
# Fills the payload of the package "office-suite" (called by tools/release/build-apps.sh):
#   <payload>/ultar-office-suite            the starter (put there by build-apps.sh)
#   <payload>/ultar-office-pick             the file window ("Open", "Save as")
#   <payload>/ultar-office-agent            the helper's door (office.* on the bus)
#   <payload>/assets/libexec/ibisOffice     the office suite, built by external/ibis-office/build.sh
#   <payload>/assets/runtime/lib/…         its loader, C library, Vulkan loader and Mesa's software Vulkan driver
#   <payload>/assets/runtime/icd/lvp.json   the driver's description (relative path)
#   <payload>/assets/fonts/…                Arabic and Latin fonts and fonts.conf
#   <payload>/assets/NOTICE …               upstream's licence texts and ours (AGPL-3.0: they travel with the binary)
# Usage: prepare-payload.sh <payload directory> <directory of the static programs>
set -euo pipefail
payload="${1:?payload directory}"; bin="${2:?program directory}"
here="$(cd "$(dirname "$0")" && pwd)"
# Exit code 77: not packed on this machine (build-apps.sh goes on without the package).
office="${ULTAR_OFFICE_BIN:-}"
[ -n "$office" ] || { echo "ULTAR_OFFICE_BIN is not set: ibisOffice is built by external/ibis-office/build.sh"; exit 77; }
[ -x "$office" ] || { echo "prepare-payload: $office is not a program" >&2; exit 1; }
static() { file "$1" | grep -Eq "statically linked|static-pie linked" || { echo "prepare-payload: $1 is not static" >&2; exit 1; }; }
for helper in ultar-office-pick ultar-office-agent; do
  [ -x "$bin/$helper" ] || { echo "prepare-payload: $helper was not built" >&2; exit 1; }
  static "$bin/$helper"
  install -m 0755 "$bin/$helper" "$payload/$helper"
done
# The office suite: only the C library, its maths and unwinding libraries may be needed (they are shipped
# below, from the system's own packages); anything else would be a library the package does not hold.
needed=$(readelf -d "$office" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort | tr '\n' ' ')
for lib in $needed; do
  case "$lib" in libc.so.6|libm.so.6|libgcc_s.so.1|ld-linux-x86-64.so.2|libdl.so.2|libpthread.so.0|librt.so.1) ;;
    *) echo "prepare-payload: ibisOffice needs $lib, which the system's packages do not hold" >&2; exit 1 ;;
  esac
done
mkdir -p "$payload/assets/libexec" "$payload/assets/licenses"
install -m 0755 "$office" "$payload/assets/libexec/ibisOffice"
strip --strip-unneeded "$payload/assets/libexec/ibisOffice"
# The runtime: taken from the packages built by tools/ultar-paketbau (ULTAR_OFFICE_RUNTIME: their directories,
# the first one that holds a library wins). Everything the program and the driver name as NEEDED, nothing else.
runtime_dirs="${ULTAR_OFFICE_RUNTIME:-/pkg/buero-laufzeit /pkg/grafik-laufzeit}"
rt="$payload/assets/runtime"; mkdir -p "$rt/lib" "$rt/icd"
# libgcc_s (unwinding, needed by every Rust program linked to a C library) is the compiler's own runtime library
# and comes, like the compiler, from the build machine (tools/ultar-paketbau/README.md, "Still taken from the
# build machine"); GCC's Runtime Library Exception allows shipping it.
find_lib() {
  local d f
  for d in $runtime_dirs; do for f in "$d/lib/$1" "$d/lib64/$1" "$d/lib/x86_64-linux-gnu/$1"; do [ -e "$f" ] && { echo "$f"; return 0; }; done; done
  if [ "$1" = libgcc_s.so.1 ]; then f="$("${CC:-gcc}" -print-file-name=libgcc_s.so.1)"; [ -e "$f" ] && { echo "$f"; return 0; }; fi
  return 1
}
queue="ld-linux-x86-64.so.2 libvulkan.so.1 libvulkan_lvp.so $needed"; seen=" "
while [ -n "$queue" ]; do
  set -- $queue; lib="$1"; shift; queue="$*"
  case "$seen" in *" $lib "*) continue ;; esac; seen="$seen$lib "
  from="$(find_lib "$lib")" || { echo "prepare-payload: $lib is in none of: $runtime_dirs (build pakete/buero-laufzeit)" >&2; exit 1; }
  install -m 0755 "$(readlink -f "$from")" "$rt/lib/$lib"
  strip --strip-unneeded "$rt/lib/$lib" 2>/dev/null || true
  queue="$queue $(readelf -d "$rt/lib/$lib" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | tr '\n' ' ')"
done
printf '{"file_format_version":"1.0.0","ICD":{"library_path":"../lib/libvulkan_lvp.so","api_version":"%s"}}\n' "${ULTAR_OFFICE_VK_API:-1.4.0}" >"$rt/icd/lvp.json"
# The licence texts of what the runtime is built from travel with it (glibc: LGPL, Mesa, LLVM, the Vulkan loader,
# zlib, libdrm, GCC's runtime library). ULTAR_OFFICE_RUNTIME_LICENSES: one directory per part, collected from the
# parts' source trees on the machine that ran ultar-paketbau (default: `lizenzen` next to the packages). The
# recipes name every source, its checksum and its licence.
lic="${ULTAR_OFFICE_RUNTIME_LICENSES:-$(dirname "${runtime_dirs%% *}")/lizenzen}"
[ -d "$lic/glibc" ] && [ -d "$lic/mesa" ] || { echo "prepare-payload: no licence texts of the runtime in $lic" >&2; exit 1; }
cp -r "$lic" "$payload/assets/licenses/runtime"
for r in grafik-laufzeit buero-laufzeit; do cp "$here/../../../tools/ultar-paketbau/pakete/$r/paket.toml" "$payload/assets/licenses/runtime/SOURCE-$r.paket.toml"; done
echo "prepare-payload: runtime: $(ls "$rt/lib" | wc -l) libraries, $(du -sm "$rt" | cut -f1) MB"
# The fonts: the system's own Arabic and Latin fonts (assets/fonts, SIL Open Font License) and a list of where
# fonts are (FONTCONFIG_FILE of the starter): the package first, then the system's when it has some.
mkdir -p "$payload/assets/fonts"
cp "$here"/../../../assets/fonts/*.ttf "$here"/../../../assets/fonts/OFL.txt "$here"/../../../assets/fonts/LIZENZ.txt "$here"/../../../assets/fonts/LICENSE-DejaVu.txt "$here"/../../../assets/fonts/SOURCES.md "$payload/assets/fonts/"
cat >"$payload/assets/fonts/fonts.conf" <<'CONF'
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
  <dir prefix="relative">.</dir>
  <dir>/usr/share/fonts</dir>
</fontconfig>
CONF
# Where the source is: the pinned upstream commit and our patch files.
src="$(dirname "$(dirname "$(dirname "$office")")")"
for f in LICENSE NOTICE COMMERCIAL-LICENSE.md docs/THIRD-PARTY-NOTICES.md docs/TRADEMARK.md; do
  [ -f "$src/$f" ] && cp "$src/$f" "$payload/assets/licenses/$(basename "$f")"
done
cp "$here/../upstream.env" "$payload/assets/licenses/SOURCE-upstream.env"
cp "$here/../README.md" "$payload/assets/licenses/SOURCE-ultar-office.md"
echo "prepare-payload: office-suite: ibisOffice $(stat -c %s "$payload/assets/libexec/ibisOffice") bytes, needs: $needed"
