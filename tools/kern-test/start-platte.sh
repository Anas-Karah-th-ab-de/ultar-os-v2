#!/usr/bin/env bash
# The boot disk driven by a process (TR-9, ADR adr-treiber-benutzermodus, docs/archiv/integration/block-bruecke.md
# "Startplatte"): a kernel built with KERN_FEATURES=startplatte carries ultar-blocktreiber in its own image.
# The owner's switch \ultar\treiberprozess names the controller the system starts from; the kernel binds no
# driver to it, starts the carried program for it before the file systems are looked for (one right:
# DEVICE_HANDLE) and mounts / through the block bridge. A second process stands by for the driver.
#  - the system starts from virtio-blk (1af4:1042), from NVMe (1b36:0010) and from the AHCI controller of
#    the q35 machine (8086:2922), each behind VT-d with interrupt remapping, with one processor and with two;
#  - kerntest and zelltest run from that disk;
#  - plattenproz abbild: a file written through a shared mapping is stored when its process ends
#    (the last mapping goes under the process lock; the store waits for the scheduler, filemap settle)
#  - plattenproz wechsel: the driver is killed while a program writes and syncs - the process that stands by
#    takes the disk over, no call fails, the file reads back as written; twice in a row;
#  - the files lie on an ext4 (ultar-data, /data) of the same disk; afterwards it is read on the host: both
#    files hold what was written, e2fsck finds the file system clean;
#  - a controller the carried driver cannot drive (NVMe with 4096-byte blocks as a second disk): the kernel's
#    own driver takes it after all, the start goes on;
#  - counter-check without IOMMU: the kernel keeps the boot disk despite the switch.
# Result: START-PLATTE: ALLES OK
set -u
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-startplatte-esp.img}"
LOG="${START_PLATTE_LOG:-out/start-platte.log}"
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/start-platte.XXXXXX")
trap 'rm -rf "$SCRATCH"' EXIT
# the build leaves its kernel where the usual one lies; gates that take the .efi itself (secureboot.sh,
# ab-test.sh, ...) must find the usual kernel again, so it is put back
EFI=kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi
# cargo's .efi is a hard link to the file in deps/: the usual kernel is put back as a file of its own (the link
# is removed first), or the copy would overwrite the kept result of this build and the next run with unchanged
# sources would test the usual kernel under this name. A kept result that was overwritten that way by an older
# version of this script is recognised (the kernel lacks the line of proc/carried.rs) and built anew.
# a kept image older than a source of the kernel or of its guest programs is built anew
if [ -s "$IMG" ] && [ -n "$(find kernel/ultar-kern/src kernel/ultar-kern/user system/services/ultar-blocktreiber -newer "$IMG" \( -name '*.rs' -o -name '*.c' \) -print -quit)" ]; then
  rm -f "$IMG"
fi
if [ ! -s "$IMG" ]; then
  [ -s "$EFI" ] && cp -p "$EFI" "$SCRATCH/kern.efi"
  bau() { KERN_FEATURES=startplatte KERN_ESP="$(basename "$IMG")" IMG=1 bash scripts/build-kern.sh >"$SCRATCH/bau.log" 2>&1; }
  bau; built=$?
  if [ "$built" = 0 ] && ! grep -aqF "aus dem kernabbild" "$EFI"; then
    rm -f "$EFI" "$(dirname "$EFI")"/deps/ultar_kern-*.efi "$IMG"
    bau; built=$?
    grep -aqF "aus dem kernabbild" "$EFI" || built=1
  fi
  rm -f "$EFI"
  [ -s "$SCRATCH/kern.efi" ] && cp -p "$SCRATCH/kern.efi" "$EFI"
  [ "$built" = 0 ] || { rm -f "$IMG"; tail -20 "$SCRATCH/bau.log"; echo "FAIL  start-platte: kernel build"; exit 1; }
fi
fail=0
count() { grep -acF -- "$2" "$1" || true; }
want() { # <log> <count> <text>
  local n; n=$(count "$1" "$3")
  if [ "$n" = "$2" ]; then echo "ok    start-platte $RUN: $3 (x$n)"; else echo "FAIL  start-platte $RUN: $3 (x$n, erwartet $2)"; fail=1; fi
}
has() { # <log> <text>
  if grep -aqF -- "$2" "$1"; then echo "ok    start-platte $RUN: $2"; else echo "FAIL  start-platte $RUN: $2"; fail=1; fi
}
# <name> <switch text>: the boot disk of a run - GPT with the start partition (the image, with the owner's
# switch) and an empty ext4 named ultar-data, which the kernel mounts writable as /data
image() {
  cp "$IMG" "$SCRATCH/esp.img"
  printf '%s\n' "$2" > "$SCRATCH/treiberprozess"
  mmd -i "$SCRATCH/esp.img" ::/ultar 2>/dev/null || true
  mcopy -o -i "$SCRATCH/esp.img" "$SCRATCH/treiberprozess" ::/ultar/treiberprozess
  rm -f "$SCRATCH/daten.img"; mke2fs -q -t ext4 "$SCRATCH/daten.img" 96M >/dev/null 2>&1
  python3 - "$SCRATCH/esp.img" "$SCRATCH/daten.img" "$SCRATCH/$1.img" <<'PY'
import struct, sys, uuid, zlib
esp, data, disk = open(sys.argv[1], "rb").read(), open(sys.argv[2], "rb").read(), sys.argv[3]
parts, at = [], 2048
for blob, kind, name in ((esp, "c12a7328-f81f-11d2-ba4b-00a0c93ec93b", "ULTAR-EFI"), (data, "0fc63daf-8483-4772-8e79-3d69d8477de4", "ultar-data")):
    n = len(blob) // 512
    parts.append((at, at + n - 1, kind, name, blob))
    at += (n + 2047) // 2048 * 2048
last_usable = at - 1; total = at + 33
table = b"".join(struct.pack("<16s16sQQQ72s", uuid.UUID(k).bytes_le, uuid.uuid4().bytes_le, a, b, 0, nm.encode("utf-16-le")).ljust(128, b"\0")
                 for a, b, k, nm, _ in parts).ljust(128 * 128, b"\0")
guid = uuid.uuid4().bytes_le
def header(cur, alt, tbl):
    h = struct.pack("<8sIIIIQQQQ16sQIII", b"EFI PART", 0x10000, 92, 0, 0, cur, alt, 34, last_usable, guid, tbl, 128, 128, zlib.crc32(table))
    return (h[:16] + struct.pack("<I", zlib.crc32(h)) + h[20:]).ljust(512, b"\0")
mbr = bytearray(512); mbr[446:462] = struct.pack("<BBBBBBBBII", 0, 0, 2, 0, 0xEE, 0xFF, 0xFF, 0xFF, 1, min(total - 1, 0xFFFFFFFF)); mbr[510:] = b"\x55\xaa"
with open(disk, "wb") as f:
    f.write(bytes(mbr) + header(1, total - 1, 2) + table)
    for a, _, _, _, blob in parts:
        f.seek(a * 512); f.write(blob)
    f.seek((total - 33) * 512); f.write(table + header(total - 1, 1, total - 33))
print(parts[1][0], len(data) // 512)
PY
}
# what plattenproz wechsel writes (kernel/ultar-kern/user/plattenproz.c `pattern`), read from the data partition
written() { # <ext4 image> <file> <mb>
  debugfs -R "dump /$2 $SCRATCH/$2" "$1" >/dev/null 2>&1 || return 1
  python3 - "$SCRATCH/$2" "$3" <<'PY'
import sys
data = open(sys.argv[1], "rb").read()
n = int(sys.argv[2]) << 20
want = bytes((((i * 2654435761) & 0xFFFFFFFFFFFFFFFF) >> 13) & 0xFF for i in range(n))
sys.exit(0 if data == want else 1)
PY
}
id_of() { case "$1" in nvme) echo 1b36:0010 ;; ahci) echo 8086:2922 ;; *) echo 1af4:1042 ;; esac; }
dev_of() {
  case "$1" in
    nvme) echo "nvme,serial=ultarstart" ;;
    ahci) echo "ide-hd,bus=ide.0" ;;
    *) echo "virtio-blk-pci,disable-legacy=on,iommu_platform=on" ;;
  esac
}
IOMMU="-device intel-iommu,intremap=on,eim=off,caching-mode=on"
for KIND in ${START_ARTEN:-virtio nvme ahci}; do
for CORES in ${START_KERNE:-1 2}; do
  RUN="$KIND-smp$CORES"
  WHERE=$(image "$RUN" "$(id_of "$KIND")")
  MACHINE="q35,kernel-irqchip=split" PREARGS="$IOMMU" DEV="$(dev_of "$KIND")" SMP="$CORES" WAIT="${WAIT:-180}" \
    timeout 900 python3 tools/kern-test/qtest.py "$SCRATCH/$RUN.img" \
    "/bin/kerntest" "/bin/plattenproz wechsel /data/w.bin 16" "/bin/zelltest" "/bin/plattenproz wechsel /data/v.bin 8" \
    "/bin/plattenproz abbild /data/m.bin 4" "zeige /proc/ultar/pci-griffe" > "$LOG.$RUN" 2>&1 || true
  want "$LOG.$RUN" 1 "-> benutzermodus (treiberprozess, /dev/ultar/pci)"
  want "$LOG.$RUN" 1 "-> ultar-blocktreiber aus dem kernabbild"
  has "$LOG.$RUN" "interrupt remapping on at"
  has "$LOG.$RUN" "auf treiberprozess "
  want "$LOG.$RUN" 1 "Ergebnis: ALLES OK"
  want "$LOG.$RUN" 1 "ZELLTEST: ALLES OK"
  want "$LOG.$RUN" 2 "PLATTENPROZ-WECHSEL: ALLES OK"
  want "$LOG.$RUN" 2 ": treiber ist prozess "
  want "$LOG.$RUN" 1 "PLATTENPROZ-ABBILD: ALLES OK"
  has "$LOG.$RUN" " bedient auftraege:"
  if grep -aqiE "kernel panic|PANIK|kerntreiber .* uebernimmt|meldet keine platte" "$LOG.$RUN"; then echo "FAIL  start-platte $RUN: panic or fallback"; fail=1; fi
  has "$LOG.$RUN" "als /data"
  # the data partition as the machine left it: both files as written, the file system clean
  # shellcheck disable=SC2086
  dd if="$SCRATCH/$RUN.img" of="$SCRATCH/nachher.img" bs=512 skip=${WHERE% *} count=${WHERE#* } status=none
  e2fsck -y -E journal_only "$SCRATCH/nachher.img" >/dev/null 2>&1 || true   # its journal first, as at every mount (7.35 a)
  for f in "w.bin 16" "v.bin 8" "m.bin 4"; do
    # shellcheck disable=SC2086
    if written "$SCRATCH/nachher.img" $f; then echo "ok    start-platte $RUN: ${f% *} on the disk as written"; else echo "FAIL  start-platte $RUN: ${f% *} on the disk"; fail=1; fi
  done
  if e2fsck -fn "$SCRATCH/nachher.img" >"$SCRATCH/fsck.log" 2>&1; then echo "ok    start-platte $RUN: ext4 clean"; else tail -5 "$SCRATCH/fsck.log"; echo "FAIL  start-platte $RUN: ext4 damaged"; fail=1; fi
  rm -f "$SCRATCH/$RUN.img"
done
done
# a controller the carried driver refuses (4096-byte blocks): the kernel's driver takes it, the start goes on
RUN="rueckfall"
image "$RUN" "1b36:0010" >/dev/null
truncate -s 64M "$SCRATCH/leer.img"
MACHINE="q35,kernel-irqchip=split" PREARGS="$IOMMU" SMP=2 WAIT="${WAIT:-180}" \
  QARGS="-drive file=$SCRATCH/leer.img,if=none,id=c,format=raw -device nvme,drive=c,serial=ultarzwei,logical_block_size=4096,physical_block_size=4096" \
  timeout 600 python3 tools/kern-test/qtest.py "$SCRATCH/$RUN.img" "platten" "/bin/hallo" > "$LOG.$RUN" 2>&1 || true
want "$LOG.$RUN" 1 "meldet keine platte"
want "$LOG.$RUN" 1 "kerntreiber nvme uebernimmt"
has "$LOG.$RUN" "Sektor 4096 B"
has "$LOG.$RUN" "Hallo vom Ultar-Kern"
# counter-check: without IOMMU the kernel keeps the boot disk despite the switch
RUN="ohne-iommu"
image "$RUN" "1af4:1042" >/dev/null
MACHINE="q35" DEV="virtio-blk-pci,disable-legacy=on" SMP=2 WAIT="${WAIT:-180}" \
  timeout 600 python3 tools/kern-test/qtest.py "$SCRATCH/$RUN.img" "/bin/hallo" > "$LOG.$RUN" 2>&1 || true
want "$LOG.$RUN" 0 "aus dem kernabbild"
has "$LOG.$RUN" "1af4:1042 -> virtio-blk"
has "$LOG.$RUN" "Hallo vom Ultar-Kern"
if [ "$fail" = 0 ]; then echo "START-PLATTE: ALLES OK"; else echo "START-PLATTE: FEHLER"; exit 1; fi
