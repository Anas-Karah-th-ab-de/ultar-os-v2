#!/usr/bin/env bash
# Drivers in user mode (SECURITY-AUDIT V-07, docs/architecture/adr-treiber-benutzermodus.md): the device
# handle /dev/ultar/pci (kernel/ultar-kern/src/svcdev/pci.rs) and the first driver in user mode,
# ultar-zufallsquelle (virtio-rng 1af4:1044), in QEMU with VT-d and interrupt remapping.
#
#  - the switch \ultar\treiberprozess names 1af4:1044: the kernel binds no driver to it ("benutzermodus");
#  - /bin/pcitest: gates (right device_handle, device window, devices the kernel keeps, one holder),
#    refused configuration writes and mappings (BAR, MSI-X table, executable), DMA buffers, teardown on
#    close, the driver end to end (bytes to /dev/random woken by the device's interrupt), a crash
#    (SIGKILL) that leaves the device free for the restart;
#  - the kernel log: the device's bus mastering and messages go off at each teardown.
# IOMMU=amd runs the same with an AMD IOMMU (AMD-Vi, `-device amd-iommu,intremap=on`): the driver's
# interrupt then goes through the device's own AMD interrupt table.
# Needs the image of `IMG=1 bash scripts/build-kern.sh`. Verdict line: PCI-GRIFF: ALLES OK.
# Log: $PCI_LOG (default out/pci-griff.log).
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${PCI_LOG:-out/pci-griff.log}"
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/pci-griff.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
# the driver as a static program (the test image has no C library)
RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-zufallsquelle \
  --target x86_64-unknown-linux-gnu --target-dir "$SCRATCH/target" || { echo "FAIL  pci: driver build"; exit 1; }
cp "$IMG" "$SCRATCH/esp.img"
mcopy -i "$SCRATCH/esp.img" "$SCRATCH/target/x86_64-unknown-linux-gnu/release/ultar-zufallsquelle" ::/bin/
mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
printf '1af4:1044\n' > "$SCRATCH/treiberprozess"
mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
UNIT="-device intel-iommu,intremap=on,eim=off,caching-mode=on"
[ "${IOMMU:-intel}" = amd ] && UNIT="-device amd-iommu,intremap=on"
MACHINE="q35,kernel-irqchip=split" PREARGS="$UNIT" \
  DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" NIC="e1000" \
  QARGS="-device virtio-rng-pci,disable-legacy=on,iommu_platform=on" SMP="${SMP:-2}" timeout 900 \
  python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "/bin/pcitest" > "$LOG" 2>&1 || true
fail=0
[ "${IOMMU:-intel}" = amd ] && { grep -aqF "AMD-Vi interrupt remapping on at" "$LOG" \
  && echo "ok    pci: amd-vi interrupt remapping" || { echo "FAIL  pci: amd-vi interrupt remapping"; fail=1; }; }
for expect in "-> benutzermodus (treiberprozess, /dev/ultar/pci)" "interrupt remapping on at" \
  "PCITEST: ALLES OK" "freigegeben: bus-master aus, meldungen aus" \
  "zufallsquelle: runde 2:"; do
  if grep -aqF -- "$expect" "$LOG"; then echo "ok    pci: $expect"; else echo "FAIL  pci: $expect"; fail=1; fi
done
# the kernel keeps the e1000 (no handle for a device a kernel driver owns)
if grep -aqE "\[treiber\] [0-9a-f:.]+ -> e1000" "$LOG" || grep -aqE "\[treiber\] .*8086:100e.* ok" "$LOG"; then
  echo "ok    pci: e1000 stays with the kernel"
else
  echo "FAIL  pci: e1000 not bound by the kernel"; fail=1
fi
grep -aE "^(ok  |FAIL) " "$LOG" | sed 's/^/      /'
if [ "$fail" = 0 ]; then echo "PCI-GRIFF: ALLES OK"; else echo "PCI-GRIFF: FEHLER (log: $LOG)"; exit 1; fi
