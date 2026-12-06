#!/usr/bin/env bash
# IOMMU fault injection in QEMU (emulated VT-d with caching mode; docs/integration/iommu.md V2b, V3):
#  - iommu quarantaene: a buffer whose IOTLB invalidation counts as not confirmed is held back, and
#    given back after the next confirmed invalidation of its domain;
#  - iommu probe: virtio-rng is offered a page outside its domain - the unit blocks the write and
#    the fault event (an interrupt of its own) reports it;
#  - iommu fehlertest: foreign memory whose removal counts as not confirmed stops the device's bus
#    mastering (virtio-rng, stopped until the next start);
#  - teardown: geraetetest unbinds and binds the e1000 twice - its buffers go back through the IOMMU
#    (the pages of its domain stay at the count of one binding, nothing is kept).
# Verdict line: IOMMU-FEHLER: ALLES OK. Log: $IOMMU_LOG (default out/iommu-fehler.log).
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${IOMMU_LOG:-out/iommu-fehler.log}"
V=",disable-legacy=on,iommu_platform=on"
PREARGS="-device intel-iommu,intremap=off,caching-mode=on" DEV="virtio-blk-pci$V" NIC="virtio-net-pci$V" \
  QARGS="-device virtio-rng-pci$V -netdev user,id=n2 -device e1000,netdev=n2" SMP="${SMP:-2}" timeout 600 \
  python3 tools/kern-test/qtest.py "$IMG" "/bin/kerntest" "iommu" "/bin/geraetetest" "iommu quarantaene" \
  "iommu probe" "iommu fehlertest" > "$LOG" 2>&1 || true
fail=0
for expect in "unit(s) on, DMA protection" "[iommu] fault events: vector" "no device gets the whole RAM" \
  "Ergebnis: ALLES OK" "iommu quarantaene: unbestaetigt -> gehalten, bestaetigt -> freigegeben (ok)" \
  "iommu probe: fremde seite unberuehrt (getrennt)" \
  "iommu fehlertest: unbestaetigtes austragen -> fehler, bus-master aus (ok)"; do
  if grep -aqF -- "$expect" "$LOG"; then echo "ok    iommu: $expect"; else echo "FAIL  iommu: $expect"; fail=1; fi
done
# the blocked write is reported with its device, and by the interrupt (not only by polling)
if grep -aqE "\[iommu\] fault [0-9]+: device [0-9a-f:.]+ \(domain [0-9]+\) address 0x[0-9a-f]+ reason 0x[0-9a-f]+ write - blocked" "$LOG"; then
  echo "ok    iommu: blocked write reported"
else
  echo "FAIL  iommu: blocked write not reported"; fail=1
fi
if grep -aqE "meldung: unterbrechung 0x[0-9a-f]+, [1-9][0-9]* mal" "$LOG"; then
  echo "ok    iommu: fault event interrupt"
else
  echo "FAIL  iommu: no fault event interrupt"; fail=1
fi
# teardown through the IOMMU: the DMA buffers on record (all devices) and the e1000's pages are the same
# before and after the unbind/bind cycles - a buffer freed past the IOMMU stays on record and the count grows
counts=$(grep -aoE "gen-intel-eth: eigene puffer \+ rmrr, [0-9]+ seiten" "$LOG" | grep -oE "[0-9]+ seiten" | sort -u)
bufs=$(grep -aoE "^dma-puffer: [0-9]+ \([0-9]+ seiten\)" "$LOG" | sort -u)
if grep -aqF "GERAETETEST: ALLES OK" "$LOG" && [ "$(grep -acF "gen-intel-eth unbound" "$LOG")" -ge 1 ] \
  && [ "$(printf '%s\n' "$counts" | grep -c .)" = 1 ] && [ "$(printf '%s\n' "$bufs" | grep -c .)" = 1 ] \
  && ! grep -aqE "dma_free .*kept" "$LOG"; then
  echo "ok    iommu: e1000 teardown gives its buffers back through the IOMMU ($counts; $bufs)"
else
  echo "FAIL  iommu: e1000 teardown (e1000: $(echo $counts); on record: $(echo $bufs))"; fail=1
fi
if grep -aqiE "kernel panic|PANIK" "$LOG"; then echo "FAIL  iommu: kernel panic"; fail=1; fi
if [ "$fail" = 0 ]; then
  echo "IOMMU-FEHLER: ALLES OK"
else
  tail -40 "$LOG"; echo "IOMMU-FEHLER: FEHLER"; exit 1
fi
