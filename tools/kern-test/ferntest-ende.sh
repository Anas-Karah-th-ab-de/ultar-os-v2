#!/usr/bin/env bash
# The laboratory's remote test never needs a hand at the machine (kernel/ultar-kern/src/ferntest.rs,
# docs/archiv/integration/installer-boot.md "Life cycle on a device"): builds a laboratory kernel (`ferntest`, faults on
# order, heartbeat of 20 s instead of 10 min), then ferntest-ende.py: three times Ctrl+Alt+Del on a PS/2 and a USB
# keyboard, also with a surface that hangs; power-off, kernel stop and a hanging kernel end in a restart. Counter-check:
# the test image's own kernel, without the feature, with the same flag file.
# IMG=<esp image> (default out/ultar-kern-esp.img, build-kern.sh IMG=1); LABOR=<kernel.efi>: not built here.
set -euo pipefail
cd "$(dirname "$0")/../.."
IMG=${IMG:-out/ultar-kern-esp.img}
W=$(mktemp -d "${TMPDIR:-/tmp}/ferntest-ende.XXXXXX")
trap 'rm -rf "$W"' EXIT
EFI=${KERN:-kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi}
if [ -z "${LABOR:-}" ]; then   # in a target directory of its own: the shipped kernel's file stays as it is
  ( cd kernel/ultar-kern && source ../../scripts/baupfad.sh && ULTAR_TEST_FEHLER=1 ULTAR_FERNTEST_HERZ_S=20 RUSTC_BOOTSTRAP=1 \
    baupfad_cargo kernel/ultar-kern build --locked --release --features "ferntest konsole" --target-dir "$PWD/target/ferntest" )
  LABOR=kernel/ultar-kern/target/ferntest/x86_64-unknown-uefi/release/ultar-kern.efi
fi
[ -f "$EFI" ] || bash scripts/build-kern.sh
FERNTEST_LABOR=0 bash tools/release/check-kern-ferntest.sh "$EFI"
echo "ok    the shipped kernel holds none of it"
if FERNTEST_LABOR=0 TESTFEHLER_LABOR=1 bash tools/release/check-kern-ferntest.sh "$LABOR"; then echo "FERNTEST-ENDE: FEHLER (gate takes a laboratory kernel)"; exit 1; fi
# the gate's second look, without the mark
sed 's/ULTAR-KENNUNG:FERNTEST=AN/ULTAR-KENNUNG:FERNTEST=AUS/' "$LABOR" > "$W/ohne-kennung.efi"
if FERNTEST_LABOR=0 TESTFEHLER_LABOR=1 bash tools/release/check-kern-ferntest.sh "$W/ohne-kennung.efi"; then
  echo "FERNTEST-ENDE: FEHLER (gate believes the mark alone)"; exit 1; fi
echo "ok    the gate refuses the laboratory kernel, also with a false mark"
echo "900 kalt" > "$W/ferntest"
head -c 400000 /dev/zero | tr '\0' ' ' > "$W/kernlog.txt"
for i in release labor; do
  cp "$IMG" "$W/$i.img"
  mmd -D s -i "$W/$i.img" ::/ultar 2>/dev/null || true
  mcopy -o -i "$W/$i.img" "$W/ferntest" "$W/kernlog.txt" ::/ultar/
done
mcopy -o -i "$W/labor.img" "$LABOR" ::/EFI/BOOT/BOOTX64.EFI
rc=0
python3 tools/kern-test/ferntest-ende.py "$W/labor.img" "$W/release.img" "$W" || rc=$?
if [ "$rc" != 0 ]; then for f in "$W"/*.log; do echo "--- $f"; tail -15 "$f"; done; fi
exit "$rc"
