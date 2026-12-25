#!/usr/bin/env bash
# Drivers in user mode (SECURITY-AUDIT V-07, docs/archiv/architecture/adr-treiber-benutzermodus.md): the device
# handle /dev/ultar/pci (kernel/ultar-kern/src/svcdev/pci.rs) and the first driver in user mode,
# ultar-zufallsquelle (virtio-rng 1af4:1044), in QEMU with VT-d and interrupt remapping.
#
#  - the switch \ultar\treiberprozess names 1af4:1044: the kernel binds no driver to it ("benutzermodus");
#  - /bin/pcitest: gates (right device_handle, device window, devices the kernel keeps, one holder),
#    refused configuration writes and mappings (BAR, MSI-X table, executable), DMA buffers, teardown on
#    close, the driver end to end (bytes to /dev/random woken by the device's interrupt), a crash
#    (SIGKILL) that leaves the device free for the restart, a DMA fault storm that ends the driver
#    (OFFEN-PLAN 7.27; FLR=1 puts the device behind a root port, where a reset gives it back);
#  - the kernel log: the device's bus mastering and messages go off at each teardown.
#  - recovery (HW-11), a second start without FLR=1: virtio-rng behind a PCIe root port, the kernel stops its
#    DMA from the console (`iommu stopp … sturm`): the driver gets EIO and ends, the teardown resets the device
#    (FLR), lifts the storm stop, the restarted driver works; then a stop that is never lifted (`fest`,
#    unconfirmed invalidation): the teardown resets the device, the next binding is refused (EIO).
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
source tools/kern-test/gate-bin.sh; gate_bin pci "$SCRATCH/target" -p ultar-zufallsquelle
cp "$IMG" "$SCRATCH/esp.img"
mcopy -i "$SCRATCH/esp.img" "$BIN/ultar-zufallsquelle" ::/bin/
mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
printf '1af4:1044\n' > "$SCRATCH/treiberprozess"
mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
UNIT="-device intel-iommu,intremap=on,eim=off,caching-mode=on"
# FLR=1: the virtio-rng behind a PCIe root port, where it can do a function level reset - after a DMA
# fault storm the next driver gets the device back; on the root bus it has none and stays stopped.
RNG="-device virtio-rng-pci,disable-legacy=on,iommu_platform=on"
[ "${FLR:-0}" = 1 ] && RNG="-device pcie-root-port,id=rp1,bus=pcie.0,chassis=1 -device virtio-rng-pci,bus=rp1,disable-legacy=on,iommu_platform=on"
# QEMU 8.2's AMD IOMMU never writes its event log (docs/archiv/integration/treiber-sicherheit.md): no DMA fault
# storm to see there, the storm part runs behind VT-d
PCIARGS=""
[ "${IOMMU:-intel}" = amd ] && UNIT="-device amd-iommu,intremap=on" && PCIARGS="ohne-sturm"
# (QEMU from 10.2 on translates an emulated device's DMA only when told to: amd-vi.sh)
[ "${IOMMU:-intel}" = amd ] && case "$(qemu-system-x86_64 -device amd-iommu,help 2>&1)" in *dma-remap=*) UNIT="$UNIT,dma-remap=on" ;; esac
# On a busy computer the faults of the device may come so slowly that the kernel ends the driver for faults that go on, before
# they are a storm (CI run 51762113224): that is right too, but the storm is what is looked at here - once more then
for versuch in 1 2 3; do
  MACHINE="q35,kernel-irqchip=split" PREARGS="$UNIT" \
    DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" NIC="e1000" \
    QARGS="$RNG" SMP="${SMP:-2}" timeout 900 \
    python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "/bin/pcitest $PCIARGS" > "$LOG" 2>&1 || true
  if grep -aqF "] fault storm: device" "$LOG" || ! grep -aqF "anhaltende dma-fehler - treiberprozess" "$LOG"; then break; fi
  echo "note  pci: run $versuch: the faults came too slowly for a storm"
done
fail=0
[ "${IOMMU:-intel}" = amd ] && { grep -aqF "AMD-Vi interrupt remapping on at" "$LOG" \
  && echo "ok    pci: amd-vi interrupt remapping" || { echo "FAIL  pci: amd-vi interrupt remapping"; fail=1; }; }
for expect in "-> benutzermodus (treiberprozess, /dev/ultar/pci)" "interrupt remapping on at" \
  "PCITEST: ALLES OK" "freigegeben: bus-master aus, meldungen aus" "zufallsquelle: runde 2:"; do
  if grep -aqF -- "$expect" "$LOG"; then echo "ok    pci: $expect"; else echo "FAIL  pci: $expect"; fail=1; fi
done
# after the storm: with a reset the next driver works, without one the device stays stopped (7.27)
STURM=("] fault storm: device" "dma-fehlersturm - treiberprozess")
if [ -n "$PCIARGS" ]; then STURM=("STURM: uebersprungen (ohne-sturm)")
elif [ "${FLR:-0}" = 1 ]; then STURM+=("STURM: neustart nach flr ok" "dma-stopp aufgehoben nach reset" "freigegeben: bus-master aus, meldungen aus, flr")
else STURM+=("STURM: geraet bleibt gestoppt (kein flr)"); fi
for expect in "${STURM[@]}"; do
  if grep -aqF -- "$expect" "$LOG"; then echo "ok    pci: $expect"; else echo "FAIL  pci: $expect"; fail=1; fi
done
# recovery after a DMA stop from the console (HW-11; once, in the run without FLR=1)
if [ "${FLR:-0}" = 0 ]; then
  LOG2="${LOG%.log}-stopp.log"
  TP="treiberprozess /bin/ultar-zufallsquelle 1af4:1044 --"
  # QEMU before 10.1 looks a device behind a bridge up under bus 0 in the tables of its AMD IOMMU: none of its DMA gets through, no
  # driver there has a first round. What can be seen then is that the stop reaches the driver and the next one is refused; that a
  # restarted driver works is seen behind VT-d.
  read -r q1 q2 < <(qemu-system-x86_64 --version | sed -nE '1s/.*version ([0-9]+)\.([0-9]+).*/\1 \2/p')
  DA="?runde 1:" NEU=("$TP --runden 1 --pause-ms 0" "?runde 1:" "?freigegeben:")
  [ "${IOMMU:-intel}" = amd ] && [ $((${q1:-0} * 100 + ${q2:-0})) -lt 1001 ] && DA="?gebunden" NEU=()
  MACHINE="q35,kernel-irqchip=split" PREARGS="$UNIT" \
    DEV="virtio-blk-pci,disable-legacy=on,iommu_platform=on" NIC="e1000" \
    QARGS="-device pcie-root-port,id=rp1,bus=pcie.0,chassis=1 -device virtio-rng-pci,bus=rp1,disable-legacy=on,iommu_platform=on" \
    SMP="${SMP:-2}" timeout 900 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" \
    "$TP --runden 0 --pause-ms 300" "$DA" "iommu stopp 1af4:1044 sturm" "?freigegeben:" "${NEU[@]}" \
    "$TP --runden 0 --pause-ms 300" "$DA" "iommu stopp 1af4:1044 fest" "?freigegeben:" \
    "$TP --runden 1 --pause-ms 0" "?FEHLER: binden" "iommu" > "$LOG2" 2>&1 || true
  for expect in "dma gestoppt: fehlersturm" "FEHLER: warten" "dma-stopp aufgehoben nach reset" \
    "freigegeben: bus-master aus, meldungen aus, flr" "dma gestoppt: invalidierung unbestaetigt" \
    "dma gestoppt (invalidierung unbestaetigt) - kein neues binden bis zum neustart" \
    "abgelehnt: dma gestoppt (invalidierung unbestaetigt)" "FEHLER: binden"; do
    if grep -aqF -- "$expect" "$LOG2"; then echo "ok    stopp: $expect"; else echo "FAIL  stopp: $expect"; fail=1; fi
  done
  # "runde 1:" three times: first driver, restart after the storm stop, third driver (once the second has given the device back)
  n=$(grep -ac "runde 1:" "$LOG2")
  if [ ${#NEU[@]} = 0 ]; then echo "note  stopp: neustart nach dem sturm hier nicht zu sehen (QEMU $q1.$q2, amd-iommu hinter einer bruecke)"
  elif [ "$n" -ge 3 ]; then echo "ok    stopp: neustart nach dem sturm arbeitet ($n x runde 1)"; else echo "FAIL  stopp: neustart nach dem sturm ($n x runde 1)"; fail=1; fi
fi
# the kernel keeps the e1000 (no handle for a device a kernel driver owns)
if grep -aqE "\[treiber\] [0-9a-f:.]+ -> e1000" "$LOG" || grep -aqE "\[treiber\] .*8086:100e.* ok" "$LOG"; then
  echo "ok    pci: e1000 stays with the kernel"
else
  echo "FAIL  pci: e1000 not bound by the kernel"; fail=1
fi
grep -aE "^(ok  |FAIL) " "$LOG" | sed 's/^/      /'
if [ "$fail" = 0 ]; then echo "PCI-GRIFF: ALLES OK"; else echo "PCI-GRIFF: FEHLER (log: $LOG ${LOG2:-})"; exit 1; fi
