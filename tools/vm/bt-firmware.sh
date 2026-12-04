#!/usr/bin/env bash
# Intel Bluetooth firmware for a system tree.
#   tools/vm/bt-firmware.sh <firmware dir> <system root>
# Copies intel/ibt-*.sfi and intel/ibt-*.ddc from <firmware dir> (a linux-firmware tree, e.g. /lib/firmware
# of an Ubuntu machine with the package linux-firmware) to <system root>/lib/firmware/intel/, uncompressed:
# ultar-btd and the kernel's loader (gen_xhci/bt.rs) read /lib/firmware/intel/ibt-<cnvi>-<cnvr>.sfi and .ddc
# whole and do not unpack; linux-firmware ships them as .zst (older trees .xz or plain).
# BT_FIRMWARE_GLOB narrows the choice (default "ibt-*", e.g. "ibt-0040-0041*" for one controller).
# Exit: 0 files written (count and size on standard output), 3 no such file in <firmware dir>, 1 any other
# failure (unpacking, a link that points nowhere, an empty result). Files of other makers are not touched.
set -euo pipefail
SRC=${1:?firmware dir}; ROOT=${2:?system root}
GLOB=${BT_FIRMWARE_GLOB:-ibt-*}
err() { echo "BT-FIRMWARE: FEHLER ($*)" >&2; exit 1; }
[ -d "$ROOT" ] || err "system root missing: $ROOT"
if [ ! -d "$SRC/intel" ]; then
  echo "BT-FIRMWARE: no $SRC/intel (package linux-firmware, or FIRMWARE_DIR=<linux-firmware tree>)" >&2; exit 3
fi
DST=$ROOT/lib/firmware/intel
n=0
for f in "$SRC"/intel/$GLOB; do
  [ -e "$f" ] || [ -L "$f" ] || continue
  base=${f##*/}
  case "$base" in
    *.sfi | *.ddc) out=$base; how=plain ;;
    *.sfi.zst | *.ddc.zst) out=${base%.zst}; how=zstd ;;
    *.sfi.xz | *.ddc.xz) out=${base%.xz}; how=xz ;;
    *) continue ;;
  esac
  [ -e "$f" ] || err "link points nowhere: $f"
  mkdir -p "$DST"
  case "$how" in
    plain) cp -L "$f" "$DST/$out" ;;
    zstd) command -v zstd >/dev/null || err "tool missing: zstd (for $base)"
          zstd -q -d -f "$f" -o "$DST/$out" || err "unpacking $base" ;;
    xz) command -v xz >/dev/null || err "tool missing: xz (for $base)"
        xz -dc "$f" >"$DST/$out" || err "unpacking $base" ;;
  esac
  [ -s "$DST/$out" ] || err "empty file: $out"
  chmod 644 "$DST/$out"
  n=$((n + 1))
done
if [ "$n" = 0 ]; then
  echo "BT-FIRMWARE: no intel/$GLOB .sfi/.ddc in $SRC (package linux-firmware)" >&2; exit 3
fi
ls "$DST"/*.sfi >/dev/null 2>&1 || err "no .sfi image among the $n files (only .ddc)"
echo "bt-firmware: $n files, $(du -sm "$DST" | cut -f1) MiB -> /lib/firmware/intel"
