#!/usr/bin/env bash
# The USB host controller driven by a process (SECURITY-AUDIT V-07, docs/integration/usb-treiber.md):
# the switch \ultar\treiberprozess names the xHCI controller 1b36:000d, the kernel binds no driver to
# it, and ultar-usbtreiber drives it through /dev/ultar/pci behind VT-d and interrupt remapping; a
# boot keyboard and a boot mouse reach the kernel as virtual input devices (/dev/ultar/uinput).
#
#  - the kernel console starts the driver with the rights device_handle and input_inject and its
#    device window (`treiberprozess … +eingabe`);
#  - usbproz pruefe voll: both devices are input nodes, a key and the pointer arrive (the host types
#    and moves through the QEMU monitor), the keyboard is pulled and plugged in again;
#  - usbproz absturz: SIGKILL to the driver – its input nodes go, the kernel stops the controller
#    (bus mastering and messages off), the driver started again takes it over;
#  - usbproz pruefe over the restarted driver;
#  - counter-check without the IOMMU: the kernel does not hand the controller over, its own driver
#    gen-xhci keeps it and the process ends with nothing to do.
# Needs the image of `IMG=1 bash scripts/build-kern.sh`. Verdict line: USB-TREIBER: ALLES OK.
# Log: $USB_TREIBER_LOG (default out/usb-treiber.log).
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${USB_TREIBER_LOG:-out/usb-treiber.log}"
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/usb-treiber.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
# the driver as a static program (the test image has no C library)
RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-usbtreiber \
  --target x86_64-unknown-linux-gnu --target-dir "${USB_TREIBER_TARGET:-$SCRATCH/target}" || { echo "FAIL  usb-treiber: driver build"; exit 1; }
cp "$IMG" "$SCRATCH/esp.img"
mcopy -i "$SCRATCH/esp.img" "${USB_TREIBER_TARGET:-$SCRATCH/target}/x86_64-unknown-linux-gnu/release/ultar-usbtreiber" ::/bin/
mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
printf '1b36:000d\n' > "$SCRATCH/treiberprozess"
mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
START="treiberprozess /bin/ultar-usbtreiber 1b36:000d +eingabe"
SMP="${SMP:-2}" timeout 1200 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" \
  "$START" "/bin/usbproz pruefe voll" "/bin/usbproz absturz" "$START" "/bin/usbproz pruefe" "zeige /proc/ultar/pci-griffe" > "$LOG" 2>&1 || true
fail=0
count() { grep -acF -- "$1" "$LOG" || true; }
want() { # <count> <text>
  local n; n=$(count "$2")
  if [ "$n" = "$1" ]; then echo "ok    usb-treiber: $2 (x$n)"; else echo "FAIL  usb-treiber: $2 (x$n, erwartet $1)"; fail=1; fi
}
want 1 "-> benutzermodus (treiberprozess, /dev/ultar/pci)"
want 2 "die rechte device_handle und input_inject"
want 2 "xhci gebunden"
want 2 "USBPROZ-PRUEFE: ALLES OK"
want 1 "USBPROZ-ABSTURZ: ALLES OK"
want 1 "geraet weg"
for expect in "interrupt remapping on at" "freigegeben: bus-master aus, meldungen aus"; do
  if grep -aqF -- "$expect" "$LOG"; then echo "ok    usb-treiber: $expect"; else echo "FAIL  usb-treiber: $expect"; fail=1; fi
done
# counter-check: without VT-d the kernel cannot isolate the controller, so the switch hands nothing
# over; the kernel's driver keeps it and the process finds nothing to take
IOMMU=0 SMP="${SMP:-2}" timeout 600 python3 tools/kern-test/usb-treiber.py "$SCRATCH/esp.img" "$START" "geraete" > "$LOG.ohne" 2>&1 || true
for expect in "behaelt der kern) - nichts zu tun" "gen-xhci"; do
  if grep -aqF -- "$expect" "$LOG.ohne"; then echo "ok    usb-treiber ohne iommu: $expect"; else echo "FAIL  usb-treiber ohne iommu: $expect"; fail=1; fi
done
if grep -aqF -- "xhci gebunden" "$LOG.ohne"; then echo "FAIL  usb-treiber ohne iommu: controller handed over without isolation"; fail=1; fi
if grep -aqiE "kernel panic|PANIK" "$LOG" "$LOG.ohne"; then echo "FAIL  usb-treiber: panic"; fail=1; fi
grep -aE "^(FEHLER) " "$LOG" | sed 's/^/      /'
if [ "$fail" = 0 ]; then echo "USB-TREIBER: ALLES OK"; else echo "USB-TREIBER: FEHLER (log: $LOG)"; exit 1; fi
