#!/usr/bin/env bash
# PCI Express while the system runs, under the kernel's own drivers and with a driver process (OFFEN-PLAN 3.20, 7.18,
# docs/integration/kernel-device-interfaces.md „PCI hot plug“, docs/integration/treiber-sicherheit.md):
#  - hot-plug slots (QEMU pcie-root-port, native hot plug): a drive, a network card, a USB controller, a bridge with a
#    card behind it put in while the system runs – set up by the kernel (buses, windows, registers, an IOMMU domain),
#    driven, taken out in order after the button, pulled without a word, put in again; nothing stays behind;
#  - a port to the outside (USB4, OFFEN-PLAN 4.10; the test names one in an ACPI table): nothing behind it is used before
#    a yes, the yes ends with the device, a no waits for open files; the port the system started through is open;
#  - errors of the link (AER, injected by QEMU): corrected ones are noted, after an uncorrected one the driver starts
#    again, after a fatal one the link is reset and the card works again; too many: the card is let go of;
#  - devices that forget what they were told (a test kernel resets them behind the driver's back): network cards,
#    virtio-blk, virtio-gpu and HDA sound start again by themselves.
# IMG=<start image> (out/ultar-kern-esp.img), TESTKERN=<kernel built with ULTAR_TEST_FEHLER=1> (built here otherwise),
# OUT=<directory for the logs>, TEILE=<parts> (stecken prozess freigabe fehler stumm ton). Verdict: PCI-HOTPLUG: ALLES OK.
set -uo pipefail
cd "$(dirname "$0")/../.."
OUT="${OUT:-out/pci-hotplug}"; mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
W=$(mktemp -d "${TMPDIR:-/tmp}/pci-hotplug.XXXXXX"); trap 'rm -rf "$W"' EXIT
if [ -z "${TESTKERN:-}" ]; then
  # shellcheck source=scripts/baupfad.sh
  ( cd kernel/ultar-kern && source ../../scripts/baupfad.sh && ULTAR_TEST_FEHLER=1 ULTAR_PANIK_S=3 ULTAR_HAENGER_S=4 RUSTC_BOOTSTRAP=1 \
    baupfad_cargo kernel/ultar-kern build --locked --release --features konsole --target-dir "$PWD/target/testkern" ) > "$OUT/bau.log" 2>&1 \
    || { tail -20 "$OUT/bau.log"; echo "PCI-HOTPLUG: FEHLER (test kernel build)"; exit 1; }
  TESTKERN=kernel/ultar-kern/target/testkern/x86_64-unknown-uefi/release/ultar-kern.efi
fi
TARGET="${PCI_HOTPLUG_TARGET:-$W/target}"
RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-netztreiber --target x86_64-unknown-linux-gnu --target-dir "$TARGET" \
  && RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-call --example pcmtest \
  --target x86_64-unknown-linux-gnu --target-dir "$TARGET" || { echo "PCI-HOTPLUG: FEHLER (driver build)"; exit 1; }
BIN="$TARGET/x86_64-unknown-linux-gnu/release"
cp "${IMG:-out/ultar-kern-esp.img}" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/ultar-compositor ::/bin/ultar-compositor-testclient 2>/dev/null || true
mcopy -o -i "$W/esp.img" "$TESTKERN" ::/EFI/BOOT/BOOTX64.EFI && mcopy -o -i "$W/esp.img" "$BIN/ultar-netztreiber" "$BIN/examples/pcmtest" ::/bin/ \
  || { echo "PCI-HOTPLUG: FEHLER (copy into the image)"; exit 1; }
if timeout 1500 python3 tools/kern-test/pci-hotplug.py "$W/esp.img" "$W" "$OUT" ${TEILE:-}; then echo "PCI-HOTPLUG: ALLES OK"
else echo "PCI-HOTPLUG: FEHLER (logs: $OUT/*.log)"; exit 1; fi
