#!/usr/bin/env bash
# Fills the payload of the package "office-suite" (called by tools/release/build-apps.sh):
#   <payload>/ultar-office-suite            the starter (put there by build-apps.sh)
#   <payload>/ultar-office-pick             the file window ("Open", "Save as")
#   <payload>/ultar-office-agent            the helper's door (office.* on the bus), when it was built
#   <payload>/assets/libexec/ibisOffice     the office suite, built by external/ibis-office/build.sh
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
  if [ -x "$bin/$helper" ]; then
    static "$bin/$helper"
    install -m 0755 "$bin/$helper" "$payload/$helper"
  elif [ "$helper" = ultar-office-pick ]; then
    echo "prepare-payload: $helper was not built" >&2; exit 1
  fi
done
# The office suite: only the C library, its maths and unwinding libraries may be needed (they come from
# /pkg/grafik-laufzeit and /pkg/buero-laufzeit); anything else would be a library the system does not have.
needed=$(readelf -d "$office" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort | tr '\n' ' ')
for lib in $needed; do
  case "$lib" in libc.so.6|libm.so.6|libgcc_s.so.1|ld-linux-x86-64.so.2|libdl.so.2|libpthread.so.0|librt.so.1) ;;
    *) echo "prepare-payload: ibisOffice needs $lib, which the system's packages do not hold" >&2; exit 1 ;;
  esac
done
mkdir -p "$payload/assets/libexec" "$payload/assets/licenses"
install -m 0755 "$office" "$payload/assets/libexec/ibisOffice"
strip --strip-unneeded "$payload/assets/libexec/ibisOffice"
# Where the source is: the pinned upstream commit and our patch files.
src="$(dirname "$(dirname "$(dirname "$office")")")"
for f in LICENSE NOTICE COMMERCIAL-LICENSE.md docs/THIRD-PARTY-NOTICES.md docs/TRADEMARK.md; do
  [ -f "$src/$f" ] && cp "$src/$f" "$payload/assets/licenses/$(basename "$f")"
done
cp "$here/../upstream.env" "$payload/assets/licenses/SOURCE-upstream.env"
cp "$here/../README.md" "$payload/assets/licenses/SOURCE-ultar-office.md"
echo "prepare-payload: office-suite: ibisOffice $(stat -c %s "$payload/assets/libexec/ibisOffice") bytes, needs: $needed"
