#!/usr/bin/env bash
# Intel firmware for a system tree: graphics (GuC), NPU and WLAN – what the kernel's drivers load at start.
#   tools/vm/intel-firmware.sh <firmware dir> <system root>
# <firmware dir> is a linux-firmware tree (e.g. /lib/firmware of an Ubuntu machine with the package linux-firmware,
# files there plain, .zst or .xz). Written uncompressed to <system root>/lib/firmware, where the kernel looks:
#   i915/mtl_guc_70.bin          intel_display/gt.rs (GUC_PATHS) – Meteor/Arrow Lake graphics
#   intel/vpu/vpu_37xx_v1.bin    intel_npu/run.rs – NPU 3720 (Meteor/Arrow Lake)
#   iwlwifi-<prefix>*.ucode/.pnvm gen_iwl.rs (KNOWN) – the newest API of each prefix the driver knows
# plus the licence texts of these families (redistribution under their terms, see WHENCE of linux-firmware): from
# <firmware dir>, else from the documentation of the distribution's packages (FIRMWARE_DOC, default /usr/share/doc:
# Ubuntu keeps no licence file in /lib/firmware). None found = exit 3 like a missing file.
# Required (missing = exit 3): GuC, vpu_37xx, iwlwifi-gl (the reference machine, Beelink GTi15: Arc 140T, NPU,
# BE200); the other WLAN prefixes are taken when present. Exit: 0 written (list on standard output), 3 a required
# file missing (names on standard error), 1 any other failure (unpacking, empty result). OFFEN-PLAN 4.21.
set -euo pipefail
SRC=${1:?firmware dir}; ROOT=${2:?system root}
DST=$ROOT/lib/firmware
err() { echo "INTEL-FIRMWARE: FEHLER ($*)" >&2; exit 1; }
[ -d "$ROOT" ] || err "system root missing: $ROOT"

# the source of <rel> (plain, .zst or .xz), empty if there is none
source_of() {
  local s
  for s in "$SRC/$1" "$SRC/$1.zst" "$SRC/$1.xz"; do
    if [ -e "$s" ]; then echo "$s"; return; fi
  done
}

# copies <source> to $DST/<rel>, unpacking it
put() {
  local src=$1 rel=$2
  mkdir -p "$(dirname "$DST/$rel")"
  case "$src" in
    *.zst) command -v zstd >/dev/null || err "tool missing: zstd (for $src)"
           zstd -q -d -f "$src" -o "$DST/$rel" || err "unpacking $src" ;;
    *.xz) command -v xz >/dev/null || err "tool missing: xz (for $src)"
          xz -dc "$src" >"$DST/$rel" || err "unpacking $src" ;;
    *) cp -L "$src" "$DST/$rel" ;;
  esac
  [ -s "$DST/$rel" ] || err "empty file: $rel"
  chmod 644 "$DST/$rel"
  echo "intel-firmware: $rel ($(du -k "$DST/$rel" | cut -f1) KiB)"
}

missing=()
for rel in i915/mtl_guc_70.bin intel/vpu/vpu_37xx_v1.bin; do
  s=$(source_of "$rel")
  if [ -n "$s" ]; then put "$s" "$rel"; else missing+=("$rel"); fi
done

# WLAN: per prefix in gen_iwl.rs KNOWN the firmware gen_iwl.rs picks, and its .pnvm. Newer linux-firmware
# names the core release (`-c107.ucode`); such a name ranks above the plain API numbers (`-101.ucode`),
# up to the newest core the driver is built and checked against (IWL_CORE_MAX, docs/archiv/integration/wlan.md):
# the Beelink's BE200 crashed with -101 (fw-error lmac 0x71, 10.12.2026), its driver speaks c107.
IWL_CORE_MAX=107
# For the reference card exactly that core, whatever the build computer's package has: Ubuntu 24.04 ends at c103, whose
# MAC_CONFIG (version 3, c107: 4) and STA_CONFIG (2, c107: 3) differ from what the driver sends – no WLAN in any image
# built there (G1, 23.12.2026, fw-error lmac 0x71). Not in the tree: taken once from linux-firmware, by its SHA-256.
IWL_PIN=iwlwifi-gl-c0-fm-c0-c107.ucode
IWL_PIN_SHA256=cb33a383c65f3bc3bb19db319f50eedcae07c2ea2e53bfb4c88173d0b51144ed
IWL_PIN_URL=${IWL_PIN_URL:-https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/plain/intel/iwlwifi/$IWL_PIN?h=20260910}
IWL_CACHE=${IWL_CACHE:-${XDG_CACHE_HOME:-${HOME:-/tmp}/.cache}/ultar-firmware}
pinned() { # prints the path of the pinned file; status 1: not to be had
  local f=$IWL_CACHE/$IWL_PIN
  if ! echo "$IWL_PIN_SHA256  $f" | sha256sum -c --status 2>/dev/null; then
    mkdir -p "$IWL_CACHE"
    curl -fsSL --retry 3 --max-time 180 -o "$f.new" "$IWL_PIN_URL" || return 1
    echo "$IWL_PIN_SHA256  $f.new" | sha256sum -c --status || { rm -f "$f.new"; echo "INTEL-FIRMWARE: $IWL_PIN has another SHA-256" >&2; return 1; }
    mv "$f.new" "$f"
  fi
  echo "$f"
}
iwl_rank() { # <api part of the name> -> rank, empty: not usable
  local v="$1"
  if [[ "$v" =~ ^c([0-9]+)$ ]]; then
    if [ "${BASH_REMATCH[1]}" -le "$IWL_CORE_MAX" ]; then echo $((BASH_REMATCH[1] + 1000)); fi
  elif [[ "$v" =~ ^[0-9]+$ ]]; then
    echo "$v"
  fi
}
for prefix in iwlwifi-gl- iwlwifi-ty-a0-gf-a0- iwlwifi-cc-a0- iwlwifi-so-a0-gf-a0- iwlwifi-ma-b0-fm-c0- iwlwifi-bz-b0-fm-c0-; do
  best=; best_api=-1
  for f in "$SRC/$prefix"*.ucode "$SRC/$prefix"*.ucode.zst "$SRC/$prefix"*.ucode.xz; do
    [ -e "$f" ] || continue
    b=${f##*/}; b=${b%.zst}; b=${b%.xz}
    api=${b##*-}; api=${api%.ucode}
    rank=$(iwl_rank "$api")
    [ -n "$rank" ] || continue
    if [ "$rank" -gt "$best_api" ]; then best=$f; best_api=$rank; fi
  done
  if [ "$prefix" = iwlwifi-gl- ] && [ "$best_api" != $((IWL_CORE_MAX + 1000)) ]; then
    # (nothing is fetched where the rest is missing: no firmware package, so no licence text either)
    if [ "${#missing[@]}" = 0 ]; then best=$(pinned) || best=; else best=; fi
  fi
  if [ -z "$best" ]; then
    if [ "$prefix" = iwlwifi-gl- ]; then missing+=("$IWL_PIN"); fi
    continue
  fi
  name=${best##*/}; name=${name%.zst}; name=${name%.xz}
  put "$best" "$name"
  # the .pnvm belongs to the full name without the API (iwlwifi-gl-c0-fm-c0-92.ucode -> iwlwifi-gl-c0-fm-c0.pnvm)
  pn=$(source_of "${name%-*}.pnvm")
  if [ -n "$pn" ]; then put "$pn" "${name%-*}.pnvm"; fi
done

# licence texts of these families, as linux-firmware names them (whichever exist)
texts=0
for l in LICENSE.i915 LICENCE.iwlwifi_firmware LICENSE.intel_vpu LICENSE.Intel WHENCE; do
  if [ -e "$SRC/$l" ]; then
    mkdir -p "$DST"; cp -L "$SRC/$l" "$DST/$l"; chmod 644 "$DST/$l"
    if [ "$l" != WHENCE ]; then texts=$((texts + 1)); fi
  fi
done
if [ "$texts" = 0 ]; then
  for d in linux-firmware linux-firmware-intel-graphics linux-firmware-intel-misc linux-firmware-intel-wireless; do
    f=${FIRMWARE_DOC:-/usr/share/doc}/$d/copyright
    if [ -s "$f" ]; then
      mkdir -p "$DST"; cp -L "$f" "$DST/LICENSE.$d"; chmod 644 "$DST/LICENSE.$d"; texts=$((texts + 1))
    fi
  done
fi
if [ "$texts" = 0 ]; then missing+=("licence texts (LICENSE.i915 ... or $d/copyright)"); fi

if [ "${#missing[@]}" -gt 0 ]; then
  echo "INTEL-FIRMWARE: missing in $SRC (package linux-firmware): ${missing[*]}" >&2
  exit 3
fi
echo "intel-firmware: $(du -sm "$DST" | cut -f1) MiB in /lib/firmware"
