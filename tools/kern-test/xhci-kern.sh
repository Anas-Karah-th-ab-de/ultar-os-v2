#!/usr/bin/env bash
# The kernel's own xHCI driver (OFFEN-PLAN 4.7b, 7.18): with its interrupt on (feature xhci-irq, off in the shipped
# kernel) under a pointer that does not stop moving, and with a controller that gives up and is set up again while
# the system runs. Unbinding: treiber-abbau.sh. IMG=<start image> (out/ultar-kern-esp.img), OUT=<log>, TESTKERN=<efi>
# (else built here), SEKUNDEN=<pointer movement, 40>. Verdict: XHCI-KERN: ALLES OK.
set -uo pipefail
cd "$(dirname "$0")/../.."
LOG="${OUT:-out/xhci-kern.log}"; mkdir -p "$(dirname "$LOG")"
W=$(mktemp -d "${TMPDIR:-/tmp}/xhci-kern.XXXXXX"); trap 'rm -rf "$W"' EXIT
if [ -z "${TESTKERN:-}" ]; then
  # shellcheck source=scripts/baupfad.sh
  ( cd kernel/ultar-kern && source ../../scripts/baupfad.sh && ULTAR_TEST_FEHLER=1 RUSTC_BOOTSTRAP=1 \
    baupfad_cargo kernel/ultar-kern build --locked --release --features "konsole xhci-irq" --target-dir "$PWD/target/xhci-irq" ) > "$LOG.bau" 2>&1 \
    || { tail -20 "$LOG.bau"; echo "XHCI-KERN: FEHLER (test kernel build)"; exit 1; }
  TESTKERN=kernel/ultar-kern/target/xhci-irq/x86_64-unknown-uefi/release/ultar-kern.efi
fi
cp "${IMG:-out/ultar-kern-esp.img}" "$W/esp.img"
mcopy -o -i "$W/esp.img" "$TESTKERN" ::/EFI/BOOT/BOOTX64.EFI || { echo "XHCI-KERN: FEHLER (copy into the image)"; exit 1; }
# programs that sleep, wake and end: core 0 goes between its main loop (interrupts on) and programs all the time, and
# every report is queued in memory for a reader, as in a session
cat > "$W/xhci-last.sh" <<'L'
leser=""
for e in /dev/input/event*; do /bin/busybox cat "$e" > /dev/null & leser="$leser $!"; done
/bin/busybox ping -q -i 0.01 127.0.0.1 > /dev/null 2>&1 & leser="$leser $!"
bis=$(($(/bin/busybox date +%s) + $1))
while [ "$(/bin/busybox date +%s)" -lt "$bis" ]; do /bin/busybox usleep 300; done
/bin/busybox kill $leser
echo LAST-ENDE
L
mcopy -o -i "$W/esp.img" "$W/xhci-last.sh" ::/bin/ || exit 1
truncate -s 32M "$W/stick.img"; mkfs.vfat "$W/stick.img" >/dev/null
if timeout 600 python3 tools/kern-test/xhci-kern.py "$W/esp.img" "$W/stick.img" "$LOG" "${SEKUNDEN:-40}"; then echo "XHCI-KERN: ALLES OK"
else echo "XHCI-KERN: FEHLER ($LOG)"; exit 1; fi
