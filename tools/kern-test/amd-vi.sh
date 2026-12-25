#!/usr/bin/env bash
# AMD-Vi in QEMU (`-device amd-iommu,intremap=on`; docs/archiv/integration/iommu.md "AMD-Vi", plan 4.3):
#  - the IVRS is read, the unit takes over (device table, command buffer, event log), every device of
#    the scan gets a domain of its own, every other requester the shared domain of the unity regions;
#  - interrupt remapping: a table per device, every other requester's interrupts aborted;
#  - the same checks as tools/kern-test/iommu-fehler.sh where QEMU's AMD IOMMU allows them: kerntest
#    iommu, geraetetest (teardown through the IOMMU), quarantaene, probe (foreign page untouched),
#    grenze (quarantine limit stops the device), fehlertest (unconfirmed removal stops the device);
#  - one more start with the CPU's hypervisor bit cleared (stands for real hardware): the drivers bind,
#    nothing is locked - before AMD-Vi every AMD machine was locked.
# Not checked here, because QEMU 8.2 (Ubuntu 24.04, CI) cannot show it: fault events (its event log
# is never written - `amdvi_test_mask` returns `reg | val`, fixed after QEMU 10.0) and the device's own
# interrupt table for writes into the interrupt window by DMA (QEMU names them requester 0xa0, the
# IOAPIC). A real MSI-X through the device's table: `IOMMU=amd bash tools/kern-test/pci-griff.sh`.
# Verdict line: AMD-VI: ALLES OK. Log: $AMD_LOG (default out/amd-vi.log).
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${AMD_LOG:-out/amd-vi.log}"
V=",disable-legacy=on,iommu_platform=on"
UNIT="-device amd-iommu,intremap=on"
# since QEMU 10.2 the unit lets an emulated device's DMA through untranslated unless it is told otherwise (8.2 does not know the word)
case "$(qemu-system-x86_64 -device amd-iommu,help 2>&1)" in *dma-remap=*) UNIT="$UNIT,dma-remap=on" ;; esac
MACHINE="q35,kernel-irqchip=split" PREARGS="$UNIT" DEV="virtio-blk-pci$V" NIC="virtio-net-pci$V" \
  QARGS="-device virtio-rng-pci$V -netdev user,id=n2 -device e1000,netdev=n2" SMP="${SMP:-2}" timeout 900 \
  python3 tools/kern-test/qtest.py "$IMG" "/bin/kerntest" "iommu" "/bin/geraetetest" "iommu quarantaene" \
  "iommu domaene" "iommu probe" "iommu grenze" "iommu fehlertest" "sicherheit" > "$LOG" 2>&1 || true
fail=0 fails=""
bad() { echo "FAIL  amd-vi: $1"; fails="$fails  FAIL $1\n"; fail=1; }
check() { # <log> <what> <fixed string expected>
  if grep -aqF -- "$3" "$1"; then echo "ok    amd-vi: $2"; else bad "$2 (missing: $3, log $1)"; fi
}
absent() { # <log> <what> <fixed string that must not appear>
  if grep -aqF -- "$3" "$1"; then bad "$2 (found: $3, log $1)"; else echo "ok    amd-vi: $2"; fi
}
check "$LOG" "unit on" "[iommu] AMD-Vi: 1/1 unit(s) on, DMA protection"
check "$LOG" "interrupt remapping on" "AMD-Vi interrupt remapping on at 1 unit(s): a table of 256 entries per device"
check "$LOG" "fault event interrupt armed" "[iommu] fault events: vector"
check "$LOG" "sicherheit: dma protection" "an (amd-vi)"
check "$LOG" "sicherheit: interrupt remapping" "unterbrechungs-umleitung an (amd-vi"
check "$LOG" "virtio-net bound" "1af4:1041 -> virtio"
check "$LOG" "kerntest" "Ergebnis: ALLES OK"
check "$LOG" "geraetetest" "GERAETETEST: ALLES OK"
check "$LOG" "quarantine" "iommu quarantaene: unbestaetigt -> gehalten, bestaetigt -> freigegeben (ok)"
check "$LOG" "wrong domain found and put right" "iommu domaene: fremde tabelle erkannt, eintrag wiederhergestellt (ok)"
check "$LOG" "foreign page untouched" "iommu probe: fremde seite unberuehrt (getrennt)"
check "$LOG" "unconfirmed removal stops the device" "iommu fehlertest: unbestaetigtes austragen -> fehler, bus-master aus (ok)"
absent "$LOG" "nothing locked" "GESPERRT"
if grep -aqE "iommu grenze: 4097 seiten unbestaetigt -> gehalten [0-9]+ seiten \(vorher [0-9]+\), bus-master aus \(ok\)" "$LOG"; then
  echo "ok    amd-vi: quarantine limit stops the device and releases its domain"
else
  bad "quarantine limit"
fi
counts=$(grep -aoE "gen-intel-eth: eigene puffer \+ rmrr, [0-9]+ seiten" "$LOG" | grep -oE "[0-9]+ seiten" | sort -u)
if [ "$(grep -acF "gen-intel-eth unbound" "$LOG")" -ge 1 ] && [ "$(printf '%s\n' "$counts" | grep -c .)" = 1 ] \
  && ! grep -aqE "dma_free .*kept" "$LOG"; then
  echo "ok    amd-vi: e1000 teardown gives its buffers back through the IOMMU ($counts)"
else
  bad "e1000 teardown (e1000: $(echo $counts))"
fi
# real hardware (hypervisor bit cleared): an AMD machine with AMD-Vi is no longer locked
# (interrupt remapping needs the split irqchip: under KVM QEMU refuses amd-iommu,intremap=on with the default)
hw="${LOG%.log}-hw.log"
cp "$IMG" "${LOG%.log}-hw.img"
MACHINE="q35,kernel-irqchip=split" PREARGS="$UNIT" CPU="max,+smep,+smap,-hypervisor" SMP=1 timeout 300 \
  python3 tools/kern-test/qtest.py "${LOG%.log}-hw.img" "sicherheit" > "$hw" 2>&1 || true
rm -f "${LOG%.log}-hw.img"
check "$hw" "real hardware: unit on" "[iommu] AMD-Vi: 1/1 unit(s) on"
check "$hw" "real hardware: virtio-net binds" "1af4:1000 -> virtio"
check "$hw" "real hardware: sicherheit says on" "an (amd-vi)"
absent "$hw" "real hardware: nothing locked" "GESPERRT"
for l in "$LOG" "$hw"; do
  if grep -aqiE "kernel panic|PANIK" "$l"; then bad "kernel panic ($l)"; fi
done
# the failed checks last, so that the tail ci.sh shows names them
if [ "$fail" = 0 ]; then echo "AMD-VI: ALLES OK"; else printf "%b" "$fails"; echo "AMD-VI: FEHLER (logs: $LOG, $hw)"; exit 1; fi
