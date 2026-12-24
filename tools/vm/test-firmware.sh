#!/usr/bin/env bash
# Test of tools/vm/intel-firmware.sh and bt-firmware.sh with stand-in files: the licence text goes with the firmware,
# from the firmware tree or from the distribution's documentation, and without one both scripts refuse.
#   bash tools/vm/test-firmware.sh      verdict: TEST-FIRMWARE: ALLES OK
set -euo pipefail
cd "$(dirname "$0")/../.."
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
bad=0
check() { # <name> <command …>
  local name=$1; shift
  if "$@"; then echo "ok    $name"; else echo "FAIL  $name"; bad=1; fi
}
code() { # <expected> <command …>
  local want=$1 got=0; shift
  "$@" >"$T/out" 2>&1 || got=$?
  [ "$got" = "$want" ] || { echo "      code $got, expected $want"; cat "$T/out"; return 1; }
}
mkdir -p "$T/fw/i915" "$T/fw/intel/vpu" "$T/doc/linux-firmware-intel-wireless" "$T/nodoc"
for f in i915/mtl_guc_70.bin intel/vpu/vpu_37xx_v1.bin iwlwifi-gl-c0-fm-c0-c107.ucode intel/ibt-0040-0041.sfi; do echo x >"$T/fw/$f"; done
echo "licence of the package" >"$T/doc/linux-firmware-intel-wireless/copyright"
new() { rm -rf "$T/root"; mkdir "$T/root"; }

new; check "intel: no licence text anywhere is refused" code 3 env FIRMWARE_DOC="$T/nodoc" bash tools/vm/intel-firmware.sh "$T/fw" "$T/root"
new; check "bt: no licence text anywhere is refused" code 1 env FIRMWARE_DOC="$T/nodoc" bash tools/vm/bt-firmware.sh "$T/fw" "$T/root"
new; check "intel: text of the package" code 0 env FIRMWARE_DOC="$T/doc" bash tools/vm/intel-firmware.sh "$T/fw" "$T/root"
check "intel: it is in the tree" cmp -s "$T/doc/linux-firmware-intel-wireless/copyright" "$T/root/lib/firmware/LICENSE.linux-firmware-intel-wireless"
new; check "bt: text of the package" code 0 env FIRMWARE_DOC="$T/doc" bash tools/vm/bt-firmware.sh "$T/fw" "$T/root"
check "bt: it is in the tree" cmp -s "$T/doc/linux-firmware-intel-wireless/copyright" "$T/root/lib/firmware/LICENCE.ibt_firmware"
echo i915 >"$T/fw/LICENSE.i915"; echo ibt >"$T/fw/LICENCE.ibt_firmware"
new; check "intel: text of the firmware tree" code 0 env FIRMWARE_DOC="$T/nodoc" bash tools/vm/intel-firmware.sh "$T/fw" "$T/root"
check "intel: it is in the tree" cmp -s "$T/fw/LICENSE.i915" "$T/root/lib/firmware/LICENSE.i915"
new; check "bt: text of the firmware tree" code 0 env FIRMWARE_DOC="$T/nodoc" bash tools/vm/bt-firmware.sh "$T/fw" "$T/root"
check "bt: it is in the tree" cmp -s "$T/fw/LICENCE.ibt_firmware" "$T/root/lib/firmware/LICENCE.ibt_firmware"
mv "$T/fw/iwlwifi-gl-c0-fm-c0-c107.ucode" "$T/other"; echo x >"$T/fw/iwlwifi-gl-c0-fm-c0-c103.ucode"
new; check "wlan: a core the driver does not speak is not taken, a pinned file with another sum neither" code 3 env FIRMWARE_DOC="$T/doc" IWL_CACHE="$T/cache" IWL_PIN_URL="file://$T/other" bash tools/vm/intel-firmware.sh "$T/fw" "$T/root"
check "wlan: nothing of it is in the tree" test -z "$(find "$T/root" "$T/cache" -name 'iwlwifi-gl*')"
mkdir -p "$T/leer"
new; check "wlan: without the firmware package nothing is fetched" code 3 env FIRMWARE_DOC="$T/doc" IWL_CACHE="$T/cache" IWL_PIN_URL="file://$T/other" bash tools/vm/intel-firmware.sh "$T/leer" "$T/root"
check "wlan: and nothing tried" bash -c '! grep -q "another SHA-256" "$1"' - "$T/out"
[ "$bad" = 0 ] && echo "TEST-FIRMWARE: ALLES OK" || { echo "TEST-FIRMWARE: FEHLER"; exit 1; }
