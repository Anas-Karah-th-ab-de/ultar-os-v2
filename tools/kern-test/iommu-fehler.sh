#!/usr/bin/env bash
# IOMMU fault injection in QEMU (emulated VT-d with caching mode; docs/integration/iommu.md V2b, V3):
#  - queued invalidation: the unit (ECAP.QI) is invalidated through the descriptor queue, every
#    check below runs over it (units of VT-d version 6 and later have nothing else);
#  - interrupt remapping (plan 4.2): on, compatibility format blocked; two more starts: virtio-rng
#    writes into the interrupt window - with its own entry the message arrives, with the handle of
#    a vector it was not given it is blocked (reason 0x22); a compatibility-format message (QEMU lets
#    it through, hardware blocks it with reason 0x25) must not stop the kernel. Its data are the
#    bytes virtio-rng writes: from the host's random source any delivery mode can come out, INIT or
#    a vector of an exception resets the machine (KVM and TCG alike; CI red since #72). For that
#    start virtio-rng reads a file of 0x48 bytes: the message QEMU lets through is then always
#    0x48484848 - fixed delivery, edge, vector 0x48 that nobody owns - and must arrive as a stray;
#  - iommu quarantaene: a buffer whose IOTLB invalidation counts as not confirmed is held back, and
#    given back after the next confirmed invalidation of its domain;
#  - iommu probe: virtio-rng is offered a page outside its domain - the unit blocks the write and
#    the fault event (an interrupt of its own) reports it;
#  - iommu grenze: a buffer one page over the quarantine's limit whose invalidation counts as not
#    confirmed stops virtio-rng and leaves nothing of its domain held (plan 4.5);
#  - iommu fehlertest: foreign memory whose removal counts as not confirmed stops the device's bus
#    mastering (virtio-rng, stopped until the next start);
#  - teardown: geraetetest unbinds and binds the e1000 twice - its buffers go back through the IOMMU
#    (the pages of its domain stay at the count of one binding, nothing is kept);
#  - no VT-d (plan 4.1, docs/integration/iommu.md "Ohne VT-d"): QEMU without intel-iommu and with
#    the CPU's hypervisor bit cleared stands for real hardware - no PCI driver binds and the bus
#    mastering the firmware left on goes off; `ohne-vtd-erlauben` in \ultar\dma-schutz lets the
#    drivers bind; `streng` locks a virtual machine too; with an AMD IOMMU (`amd-iommu`, no AMD-Vi
#    in the kernel) the same lock, named as such (plan 4.3).
# Verdict line: IOMMU-FEHLER: ALLES OK. Log: $IOMMU_LOG (default out/iommu-fehler.log).
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${IOMMU_LOG:-out/iommu-fehler.log}"
V=",disable-legacy=on,iommu_platform=on"
IOMMU_DEV="-device intel-iommu,intremap=on,eim=off,caching-mode=on"
# interrupt remapping in QEMU needs the split irqchip under KVM (ignored by TCG)
MACHINE="q35,kernel-irqchip=split" PREARGS="$IOMMU_DEV" DEV="virtio-blk-pci$V" NIC="virtio-net-pci$V" \
  QARGS="-device virtio-rng-pci$V -netdev user,id=n2 -device e1000,netdev=n2" SMP="${SMP:-2}" timeout 600 \
  python3 tools/kern-test/qtest.py "$IMG" "/bin/kerntest" "iommu" "/bin/geraetetest" "iommu quarantaene" \
  "iommu probe" "iommu grenze" "iommu fehlertest" > "$LOG" 2>&1 || true
fail=0
for expect in "unit(s) on, DMA protection" " queued-invalidation" \
  "interrupt remapping on at 1 unit(s): 256 entries, compatibility format blocked" \
  "unterbrechungs-umleitung: an" "[iommu] fault events: vector" "no device gets the whole RAM" \
  "Ergebnis: ALLES OK" "iommu quarantaene: unbestaetigt -> gehalten, bestaetigt -> freigegeben (ok)" \
  "iommu probe: fremde seite unberuehrt (getrennt)" \
  "iommu fehlertest: unbestaetigtes austragen -> fehler, bus-master aus (ok)" \
  "quarantine over its limit (4096 pages): device"; do
  if grep -aqF -- "$expect" "$LOG"; then echo "ok    iommu: $expect"; else echo "FAIL  iommu: $expect"; fail=1; fi
done
# the quarantine's limit (plan 4.5): over it the device stops and its domain is released
if grep -aqE "iommu grenze: 4097 seiten unbestaetigt -> gehalten [0-9]+ seiten \(vorher [0-9]+\), bus-master aus \(ok\)" "$LOG"; then
  echo "ok    iommu: quarantine limit stops the device and releases its domain"
else
  echo "FAIL  iommu: quarantine limit"; fail=1
fi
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
# without VT-d: one short start per case, on a copy of the image with or without \ultar\dma-schutz
novtd() { # <name> <cpu> <file content or empty>
  local img="${LOG%.log}-$1.img" log="${LOG%.log}-$1.log"
  cp "$IMG" "$img"
  if [ -n "$3" ]; then
    printf '%s\n' "$3" > "$img.txt"
    mmd -i "$img" ::/ultar 2>/dev/null || true
    mcopy -o -i "$img" "$img.txt" ::/ultar/dma-schutz
  fi
  CPU="$2" SMP=1 timeout 300 python3 tools/kern-test/qtest.py "$img" "sicherheit" > "$log" 2>&1 || true
  rm -f "$img" "$img.txt"
  echo "$log"
}
check() { # <log> <what> <fixed string expected>
  if grep -aqF -- "$3" "$1"; then echo "ok    iommu: $2"; else echo "FAIL  iommu: $2 (missing: $3, log $1)"; fail=1; fi
}
absent() { # <log> <what> <fixed string that must not appear>
  if grep -aqF -- "$3" "$1"; then echo "FAIL  iommu: $2 (found: $3, log $1)"; fail=1; else echo "ok    iommu: $2"; fi
}
# interrupt remapping: one start for the own and the foreign handle, one for the old format
irstart() { # <name> <virtio-rng options> <commands...>
  local name="$1" rng="$2" img="${LOG%.log}-ir-$1.img" log="${LOG%.log}-ir-$1.log"; shift 2
  cp "$IMG" "$img"
  MACHINE="q35,kernel-irqchip=split" PREARGS="$IOMMU_DEV" DEV="virtio-blk-pci$V" NIC="virtio-net-pci$V" \
    QARGS="$rng" SMP=1 timeout 300 python3 tools/kern-test/qtest.py "$img" "$@" > "$log" 2>&1 || true
  rm -f "$img"
  echo "$log"
}
ir1=$(irstart fremd "-device virtio-rng-pci$V" "iommu umleitung eigen" "iommu umleitung fremd" "sicherheit")
check "$ir1" "remapping: own entry delivers the message" "iommu umleitung eigen: nachrichten 1, fehler 0"
check "$ir1" "remapping: a vector the device was not given is blocked" "interrupt message blocked: entry not present (reason 0x22)"
check "$ir1" "remapping: verdict foreign handle" "iommu umleitung fremd: nachrichten 0, fehler 1 (grund 0x22)"
check "$ir1" "remapping: sicherheit says on" "unterbrechungs-umleitung an"
# the old-format message carries fixed data (0x48484848, see the head of this file), not the host's random bytes
rngfile="${LOG%.log}-ir-rng.bin"
head -c 1048576 /dev/zero | tr '\0' 'H' > "$rngfile"
ir2=$(irstart alt "-object rng-random,id=rngf,filename=$rngfile -device virtio-rng-pci$V,rng=rngf" "iommu umleitung alt" "sicherheit")
rm -f "$rngfile"
check "$ir2" "remapping: old-format message does not stop the kernel" "iommu umleitung alt: nachrichten 0, fehler 0 (grund 0x0), verirrt 1"
check "$ir2" "remapping: kernel answers after the old-format message" "unterbrechungs-umleitung an"
hw=$(novtd hw "max,+smep,+smap,-hypervisor" "")
check "$hw" "no VT-d on real hardware: virtio-net locked" "1af4:1000 GESPERRT: no VT-d on this machine"
check "$hw" "no VT-d on real hardware: sicherheit says locked" "dma-schutz (vt-d) keine (kein vt-d) - dma-geraete gesperrt"
check "$hw" "no VT-d on real hardware: firmware bus mastering off" "locked, bus mastering the firmware left on is off"
absent "$hw" "no VT-d on real hardware: no driver bound" "1af4:1000 -> "
allow=$(novtd erlaubt "max,+smep,+smap,-hypervisor" "ohne-vtd-erlauben")
check "$allow" "no VT-d, allowed by the owner: virtio-net binds" "1af4:1000 -> virtio"
check "$allow" "no VT-d, allowed by the owner: sicherheit says so" "vom inhaber erlaubt, geraete ungeschuetzt"
absent "$allow" "no VT-d, allowed by the owner: nothing locked" "GESPERRT"
vm=$(novtd vm "max,+smep,+smap" "")
check "$vm" "no VT-d in a virtual machine: virtio-net binds" "1af4:1000 -> virtio"
check "$vm" "no VT-d in a virtual machine: sicherheit says so" "virtuelle maschine ohne vt-d"
strict=$(novtd streng "max,+smep,+smap" "streng")
check "$strict" "no VT-d, streng: a virtual machine is locked too" "1af4:1000 GESPERRT"
# an AMD IOMMU (plan 4.3): named as not supported, handled as no VT-d (real hardware: locked)
amd=$(PREARGS="-device amd-iommu" novtd amd "max,+smep,+smap,-hypervisor" "")
check "$amd" "AMD IOMMU named as not supported" "AMD IOMMU (IVRS) present - not supported by this kernel"
check "$amd" "AMD IOMMU: sicherheit says locked" "dma-schutz (vt-d) keine (amd-vi nicht unterstuetzt) - dma-geraete gesperrt"
check "$amd" "AMD IOMMU: virtio-net locked" "1af4:1000 GESPERRT"
for l in "$hw" "$allow" "$vm" "$strict" "$ir1" "$ir2" "$amd"; do
  if grep -aqiE "kernel panic|PANIK" "$l"; then echo "FAIL  iommu: kernel panic ($l)"; fail=1; fi
done
if [ "$fail" = 0 ]; then
  echo "IOMMU-FEHLER: ALLES OK"
else
  tail -40 "$LOG"; echo "IOMMU-FEHLER: FEHLER"; exit 1
fi
