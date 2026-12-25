#!/usr/bin/env bash
# The brightness of a monitor on its way from a program to DDC/CI and back (OFFEN-PLAN 4.15, docs/archiv/integration/intel-display.md):
# QEMU has no monitor that speaks DDC/CI, so a test kernel puts one made of memory behind the screen (`testfehler schirm`, at 30
# of 100). A program finds none before; after it, it reads 300 permille, sets 750, hears the monitor say so, puts 300 back;
# /proc/ultar/anzeige names the value. The wires themselves: cargo test in drivers/kernel/intel-display; a real monitor:
# geraet-helligkeit.sh.
# IMG=<start image>, TESTKERN=<kernel built with ULTAR_TEST_FEHLER=1> (built here otherwise), OUT=<log>. Verdict: HELLIGKEIT-VM: ALLES OK.
set -uo pipefail
cd "$(dirname "$0")/../.."
LOG="${OUT:-out/helligkeit.log}"; mkdir -p "$(dirname "$LOG")"
W=$(mktemp -d "${TMPDIR:-/tmp}/helligkeit.XXXXXX"); trap 'rm -rf "$W"' EXIT
if [ -z "${TESTKERN:-}" ]; then
  # shellcheck source=scripts/baupfad.sh
  ( cd kernel/ultar-kern && source ../../scripts/baupfad.sh && ULTAR_TEST_FEHLER=1 ULTAR_PANIK_S=3 ULTAR_HAENGER_S=4 RUSTC_BOOTSTRAP=1 \
    baupfad_cargo kernel/ultar-kern build --locked --release --features konsole --target-dir "$PWD/target/testkern" ) > "$W/bau.log" 2>&1 \
    || { tail -20 "$W/bau.log"; echo "HELLIGKEIT-VM: FEHLER (test kernel build)"; exit 1; }
  TESTKERN=kernel/ultar-kern/target/testkern/x86_64-unknown-uefi/release/ultar-kern.efi
fi
source tools/kern-test/gate-bin.sh; gate_bin helligkeit "${HELLIGKEIT_TARGET:-$W/target}" -p ultar-hal-gfx --example helligkeit
cp "${IMG:-out/ultar-kern-esp.img}" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/ultar-compositor ::/bin/ultar-compositor-testclient 2>/dev/null || true
mcopy -o -i "$W/esp.img" "$TESTKERN" ::/EFI/BOOT/BOOTX64.EFI && mcopy -o -i "$W/esp.img" "$BIN/examples/helligkeit" ::/bin/ \
  || { echo "HELLIGKEIT-VM: FEHLER (copy into the image)"; exit 1; }
timeout 300 python3 tools/kern-test/qtest.py "$W/esp.img" "/bin/helligkeit" "testfehler schirm" "/bin/helligkeit pruefen" \
  "cat /proc/ultar/anzeige" > "$LOG" 2>&1 || true
fail=0
want() { if [ "$2" = 0 ]; then echo "ok    helligkeit: $1"; else echo "FAIL  helligkeit: $1"; fail=1; fi; }
has() { grep -aqF -- "$1" "$LOG"; }
has "HELLIGKEIT: KEINE"; want "no monitor that speaks: the program is told so" $?
has "helligkeit 300"; want "asked: 30 of 100" $?
has "gesetzt 750, der Bildschirm sagt 750"; want "set, and the monitor says so" $?
has "gesetzt 300, der Bildschirm sagt 300" && has "HELLIGKEIT: ALLES OK"; want "put back" $?
has "helligkeit0=30/100"; want "/proc/ultar/anzeige names it" $?
if [ "$fail" = 0 ]; then echo "HELLIGKEIT-VM: ALLES OK"; else tail -30 "$LOG"; echo "HELLIGKEIT-VM: FEHLER (log: $LOG)"; exit 1; fi
