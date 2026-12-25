#!/usr/bin/env bash
# A disk driven by a process (TR-9, ADR adr-treiber-benutzermodus, docs/archiv/integration/block-bruecke.md):
# the owner's switch \ultar\treiberprozess names virtio-blk 1af4:1042, the kernel binds no driver to
# it, and ultar-blocktreiber drives it through /dev/ultar/pci behind VT-d and interrupt remapping.
# The kernel's block layer asks the process over the block bridge and waits in place; the waiting
# processor runs the driver itself (proc::lend). The start disk stays with the kernel driver
# (transitional virtio-blk 1af4:1001, which the switch does not name).
#  - the kernel console starts the driver with the one right DEVICE_HANDLE (`treiberprozess`);
#  - `platten probe`: read in pieces, write, flush, read back - from the console (no thread waits);
#  - `einhaengen`: the disk's ext4 appears below /media; plattenproz lies: files read by a program,
#    two at the same time - threads wait in system calls and lend their processors;
#  - plattenproz absturz: SIGKILL - the disk stays without driver, a read fails in time; the driver
#    started again takes the same disk and the file reads;
#  - a driver that breaks the rule of the bridge (a system call that is not made on loan, no answer in time):
#    the request fails after its time, the kernel goes on;
#  - all of it with one processor and with two; counter-check without IOMMU: the kernel keeps the disk;
#  - the same with an NVMe controller (1b36:0010) as the second disk: `ultar-blocktreiber --nvme`,
#    with a SATA disk at the AHCI controller of the q35 machine (8086:2922): `--ahci`, and with an SD
#    card in the slot of QEMU's SD host controller (1b36:0007, class 08/05): `--sdhci`, and with an ATA
#    disk at a PIIX3 IDE controller in compatibility mode (8086:7010, ports 0x1f0/0x3f6 through the
#    kernel's port calls): `--ide`.
# Result: PLATTEN-TREIBER: ALLES OK
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
LOG="${PLATTEN_TREIBER_LOG:-out/platten-treiber.log}"
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/platten-treiber.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
source tools/kern-test/gate-bin.sh; gate_bin platten-treiber "${PLATTEN_TREIBER_TARGET:-$SCRATCH/target}" -p ultar-blocktreiber
cp "$IMG" "$SCRATCH/esp.img"
mcopy -i "$SCRATCH/esp.img" "$BIN/ultar-blocktreiber" ::/bin/
mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
# the owner's switch names the one disk of the run (nothing else of the machine leaves the kernel)
schalter() {
  case "$1" in nvme) echo 1b36:0010 ;; ahci) echo 8086:2922 ;; sdhci) echo 1b36:0007 ;; ide) echo 8086:7010 ;; *) echo 1af4:1042 ;; esac > "$SCRATCH/treiberprozess"
  mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
}
# the second disk: ext4 on the whole disk with three files of known content
mkdir "$SCRATCH/inhalt"
python3 - "$SCRATCH/inhalt" > "$SCRATCH/summen" <<'PY'
import hashlib, sys
def content(seed, n):
    out = b""
    i = 0
    while len(out) < n:
        out += hashlib.sha256(f"{seed}-{i}".encode()).digest(); i += 1
    return out[:n]
for name, n in (("eins.bin", 700_000), ("zwei.bin", 300_001), ("drei.bin", 150_000)):
    data = content(name, n)
    open(f"{sys.argv[1]}/{name}", "wb").write(data)
    s = 0
    for b in data:
        s = (s * 31 + b) & 0xffffffff
    print(name, (s + n) & 0xffffffff)
PY
sum_of() { awk -v f="$1" '$1 == f { print $2 }' "$SCRATCH/summen"; }
truncate -s 64M "$SCRATCH/platte.img"
mkfs.ext4 -q -F -O ^metadata_csum_seed,^orphan_file -d "$SCRATCH/inhalt" "$SCRATCH/platte.img" || { echo "FAIL  platten-treiber: mkfs.ext4"; exit 1; }
truncate -s 64M "$SCRATCH/leer.img"  # (for runs without the files: an ext4 the kernel sees at the start would become its root)
# what differs between the two kinds of disk: the console line that starts the driver, the device
start_of() {
  case "$1" in
    nvme) echo "treiberprozess /bin/ultar-blocktreiber 1b36:0010 -- --nvme" ;;
    ahci) echo "treiberprozess /bin/ultar-blocktreiber 8086:2922 -- --ahci" ;;
    sdhci) echo "treiberprozess /bin/ultar-blocktreiber 1b36:0007 -- --sdhci" ;;
    ide) echo "treiberprozess /bin/ultar-blocktreiber 8086:7010 -- --ide" ;;
    *) echo "treiberprozess /bin/ultar-blocktreiber 1af4:1042" ;;
  esac
}
device_of() {
  case "$1" in
    nvme) echo "nvme,drive=c,serial=ultarzwei" ;;
    ahci) echo "ide-hd,drive=c,bus=ide.0" ;;
    sdhci) echo "sdhci-pci -device sd-card,drive=c" ;;
    ide) echo "piix3-ide,id=pide -device ide-hd,drive=c,bus=pide.0" ;;
    *) echo "virtio-blk-pci,drive=c,disable-legacy=on$2" ;;
  esac
}
LIES="/bin/plattenproz lies @/eins.bin $(sum_of eins.bin) @/zwei.bin $(sum_of zwei.bin)"
DREI="/bin/plattenproz lies @/drei.bin $(sum_of drei.bin)"
fail=0
count() { grep -acF -- "$2" "$1" || true; }
want() { # <log> <count> <text>
  local n; n=$(count "$1" "$3")
  if [ "$n" = "$2" ]; then echo "ok    platten-treiber $RUN: $3 (x$n)"; else echo "FAIL  platten-treiber $RUN: $3 (x$n, erwartet $2)"; fail=1; fi
}
for KIND in ${PLATTEN_ARTEN:-virtio nvme ahci sdhci ide}; do
START=$(start_of "$KIND")
schalter "$KIND"
for CORES in ${PLATTEN_KERNE:-1 2}; do
  RUN="$KIND-smp$CORES"
  cp "$SCRATCH/platte.img" "$SCRATCH/platte-$CORES.img"
  MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
    QARGS="-drive file=$SCRATCH/platte-$CORES.img,if=none,id=c,format=raw -device $(device_of "$KIND" ,iommu_platform=on)" \
    SMP="$CORES" WAIT="${WAIT:-180}" timeout 1500 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" \
    "$START" "/bin/plattenproz warte" "platten" "platten probe 1" "lesen 1 2" "einhaengen" "$LIES" \
    "/bin/plattenproz absturz @/drei.bin" "$START" "/bin/plattenproz warte" "$DREI" "platten probe 1" \
    "zeige /proc/ultar/pci-griffe" > "$LOG.$RUN" 2>&1 || true
  want "$LOG.$RUN" 1 "-> benutzermodus (treiberprozess, /dev/ultar/pci)"
  want "$LOG.$RUN" 2 "nur das recht device_handle"
  want "$LOG.$RUN" 2 "(treiberprozess, blockbruecke)"
  want "$LOG.$RUN" 2 "PLATTENPROZ-WARTE: ALLES OK"
  want "$LOG.$RUN" 2 "PLATTEN-PROBE: ALLES OK"
  want "$LOG.$RUN" 2 "PLATTENPROZ-LIES: ALLES OK"
  want "$LOG.$RUN" 1 "PLATTENPROZ-ABSTURZ: ALLES OK"
  # a card behind the SD host controller is a removable drive: mounted writable (OFFEN-PLAN 9.10c,
  # kernel-fat-schreiben.md); the disks of the other controllers stay read-only
  if [ "$KIND" = sdhci ]; then want "$LOG.$RUN" 1 "(writable, nachtraeglich)"; else want "$LOG.$RUN" 1 "(nur lesen, nachtraeglich)"; fi
  for expect in "interrupt remapping on at" "freigegeben: bus-master aus, meldungen aus" " bedient auftraege:"; do
    if grep -aqF -- "$expect" "$LOG.$RUN"; then echo "ok    platten-treiber $RUN: $expect"; else echo "FAIL  platten-treiber $RUN: $expect"; fail=1; fi
  done
  if grep -aqiE "kernel panic|PANIK" "$LOG.$RUN"; then echo "FAIL  platten-treiber $RUN: panic"; fail=1; fi
  # the disk holds what it held: the probe put its sector back, nothing else writes
  if cmp -s "$SCRATCH/platte.img" "$SCRATCH/platte-$CORES.img"; then echo "ok    platten-treiber $RUN: disk unchanged after the probes"; else echo "FAIL  platten-treiber $RUN: disk changed"; fail=1; fi
done
done
# an NVMe controller that moves at most two pages a command (MDTS 1): every larger request of the
# bridge goes in pieces, the files still read
case " ${PLATTEN_ARTEN:-nvme} " in *" nvme "*)
  RUN="nvme-stuecke"
  schalter nvme
  MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
    QARGS="-drive file=$SCRATCH/platte.img,if=none,id=c,format=raw,readonly=on -device nvme,drive=c,serial=ultarzwei,mdts=1" \
    SMP=2 WAIT="${WAIT:-180}" timeout 900 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" \
    "$(start_of nvme)" "/bin/plattenproz warte" "lesen 1 2" "einhaengen" "$LIES" "$DREI" > "$LOG.$RUN" 2>&1 || true
  want "$LOG.$RUN" 1 "hoechstens 8 KiB je befehl"
  want "$LOG.$RUN" 1 "PLATTENPROZ-WARTE: ALLES OK"
  want "$LOG.$RUN" 2 "PLATTENPROZ-LIES: ALLES OK"
  if grep -aqiE "kernel panic|PANIK" "$LOG.$RUN"; then echo "FAIL  platten-treiber $RUN: panic"; fail=1; fi
;; esac
# an SD card of 4 GiB: QEMU makes it an SDHC card (addressed in blocks, CSD version 2), the smaller one
# of the runs above is an SDSC card (addressed in bytes, CSD version 1)
case " ${PLATTEN_ARTEN:-sdhci} " in *" sdhci "*)
  RUN="sdhci-hc"
  schalter sdhci
  cp "$SCRATCH/platte.img" "$SCRATCH/karte-hc.img"; truncate -s 4G "$SCRATCH/karte-hc.img"
  MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
    QARGS="-drive file=$SCRATCH/karte-hc.img,if=none,id=c,format=raw -device $(device_of sdhci)" \
    SMP=2 WAIT="${WAIT:-180}" timeout 900 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" \
    "$(start_of sdhci)" "/bin/plattenproz warte" "platten probe 1" "einhaengen" "$LIES" "$DREI" > "$LOG.$RUN" 2>&1 || true
  want "$LOG.$RUN" 1 "4096 MB, sd-karte (sdhc/sdxc)"
  want "$LOG.$RUN" 1 "PLATTEN-PROBE: ALLES OK"
  want "$LOG.$RUN" 2 "PLATTENPROZ-LIES: ALLES OK"
  if grep -aqiE "kernel panic|PANIK" "$LOG.$RUN"; then echo "FAIL  platten-treiber $RUN: panic"; fail=1; fi
;; esac
# the port calls of the device handle: an IDE controller in compatibility mode reaches its two
# channels and nothing else of the machine (keyboard controller, reset port, PCI configuration)
case " ${PLATTEN_ARTEN:-ide} " in *" ide "*)
  RUN="ide-ports"
  schalter ide
  MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
    QARGS="-drive file=$SCRATCH/leer.img,if=none,id=c,format=raw -device $(device_of ide)" \
    SMP=1 WAIT="${WAIT:-180}" timeout 600 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" \
    "treiberprozess /bin/plattenproz 8086:7010 -- ports" "/bin/plattenproz ruhe 3" > "$LOG.$RUN" 2>&1 || true
  want "$LOG.$RUN" 1 "PLATTENPROZ-PORTS: ALLES OK"
  want "$LOG.$RUN" 0 "FEHLER "
  if grep -aqiE "kernel panic|PANIK" "$LOG.$RUN"; then echo "FAIL  platten-treiber $RUN: panic"; fail=1; fi
;; esac
# an ext4 as an older mkfs lays it out (1 KiB blocks, 256-byte inodes: the inodes of the three files lie
# in two blocks, the one of the file never read is not in memory): without a driver its name cannot be
# looked up - that is an I/O error, not a missing file (seen on the CI runner whose mkfs makes this layout)
case " ${PLATTEN_ARTEN:-virtio} " in *" virtio "*)
  RUN="virtio-layout"
  schalter virtio
  truncate -s 64M "$SCRATCH/platte-1k.img"
  mkfs.ext4 -q -F -b 1024 -I 256 -O ^metadata_csum_seed,^orphan_file -d "$SCRATCH/inhalt" "$SCRATCH/platte-1k.img" || { echo "FAIL  platten-treiber: mkfs.ext4 (1k)"; exit 1; }
  MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
    QARGS="-drive file=$SCRATCH/platte-1k.img,if=none,id=c,format=raw -device $(device_of virtio ,iommu_platform=on)" \
    SMP=2 WAIT="${WAIT:-180}" timeout 900 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" \
    "$(start_of virtio)" "/bin/plattenproz warte" "einhaengen" "$LIES" "/bin/plattenproz absturz @/drei.bin" \
    "$(start_of virtio)" "/bin/plattenproz warte" "$DREI" > "$LOG.$RUN" 2>&1 || true
  want "$LOG.$RUN" 2 "PLATTENPROZ-WARTE: ALLES OK"
  want "$LOG.$RUN" 2 "PLATTENPROZ-LIES: ALLES OK"
  want "$LOG.$RUN" 1 "PLATTENPROZ-ABSTURZ: ALLES OK"
  if grep -aqiE "kernel panic|PANIK" "$LOG.$RUN"; then echo "FAIL  platten-treiber $RUN: panic"; fail=1; fi
;; esac
# a driver that breaks the bridge's rule with a request in hand (plattenproz treiber): a system call
# that is not made on loan, then one that computes past the request's time without answering. With one processor nobody else can run
# the driver: each request fails after its time, the console is back and programs run on.
# With two the second read comes while the driver still computes: it fails at once, not after a time of its own.
BAD="treiberprozess /bin/plattenproz 1af4:1042 -- treiber"
schalter virtio
for CORES in ${PLATTEN_KERNE:-1 2}; do
  RUN="regelbruch-smp$CORES"
  again=(); [ "$CORES" = 1 ] || again=("lesen 1 1")
  MACHINE="q35,kernel-irqchip=split" PREARGS="-device intel-iommu,intremap=on,eim=off,caching-mode=on" \
    QARGS="-drive file=$SCRATCH/leer.img,if=none,id=c,format=raw -device virtio-blk-pci,drive=c,disable-legacy=on,iommu_platform=on" \
    SMP="$CORES" WAIT="${WAIT:-180}" timeout 900 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" \
    "$BAD frech" "/bin/plattenproz warte" "lesen 1 0" "/bin/plattenproz ende" \
    "$BAD haengt" "/bin/plattenproz warte" "lesen 1 0" "${again[@]}" "/bin/plattenproz ende" "zeige /proc/ultar/pci-griffe" > "$LOG.$RUN" 2>&1 || true
  want "$LOG.$RUN" 2 "PLATTENPROZ-TREIBER: BEREIT"
  want "$LOG.$RUN" 2 "PLATTENPROZ-WARTE: ALLES OK"
  want "$LOG.$RUN" 2 "PLATTENPROZ-ENDE: ALLES OK"
  # (with two processors the other one makes the put-off call: the first request may be answered)
  [ "$CORES" = 1 ] && want "$LOG.$RUN" 2 "Fehler: treiberprozess antwortet nicht"
  [ "$CORES" = 1 ] || want "$LOG.$RUN" 2 "Fehler: treiberprozess antwortet nicht"
  n=$(sed -n '/BEREIT (haengt)/,$p' "$LOG.$RUN" | grep -ac "ohne antwort" || true)
  if [ "$n" = 1 ]; then echo "ok    platten-treiber $RUN: a driver that hangs costs its time once"; else echo "FAIL  platten-treiber $RUN: a driver that hangs costs its time $n times"; fail=1; fi
  if grep -aqiE "kernel panic|PANIK" "$LOG.$RUN"; then echo "FAIL  platten-treiber $RUN: panic"; fail=1; fi
done
# counter-check: without VT-d the kernel cannot isolate the disk and keeps its own driver although
# the switch names it; the driver process finds nothing to take and ends
for KIND in ${PLATTEN_ARTEN:-virtio nvme ahci sdhci ide}; do
  RUN="$KIND-ohne-iommu"
  schalter "$KIND"
  MACHINE="q35" QARGS="-drive file=$SCRATCH/leer.img,if=none,id=c,format=raw -device $(device_of "$KIND" "")" \
    SMP=2 WAIT="${WAIT:-180}" timeout 600 python3 tools/kern-test/qtest.py "$SCRATCH/esp.img" "$(start_of "$KIND")" "/bin/plattenproz ruhe 3" "platten" > "$LOG.$RUN" 2>&1 || true
  [ "$KIND" = virtio ] && want "$LOG.$RUN" 1 "1af4:1042 -> virtio-blk"
  [ "$KIND" = nvme ] && want "$LOG.$RUN" 1 "[nvme] nvme0n1:"
  [ "$KIND" = ahci ] && want "$LOG.$RUN" 1 "[ahci] sata0:"
  [ "$KIND" = sdhci ] && want "$LOG.$RUN" 1 "[sdhci] sd"
  [ "$KIND" = ide ] && want "$LOG.$RUN" 1 "[ide] ide0:"
  want "$LOG.$RUN" 1 "behaelt der kern) - nichts zu tun"
  want "$LOG.$RUN" 0 "-> benutzermodus"
  want "$LOG.$RUN" 0 "(treiberprozess, blockbruecke)"
done
grep -ahE "^(FEHLER) " "$LOG".* | sed 's/^/      /'
if [ "$fail" = 0 ]; then echo "PLATTEN-TREIBER: ALLES OK"; else echo "PLATTEN-TREIBER: FEHLER (log: $LOG.*)"; exit 1; fi
