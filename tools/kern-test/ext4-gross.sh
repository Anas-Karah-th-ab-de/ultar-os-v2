#!/usr/bin/env bash
# A file larger than the kernel holds in memory (limit 64 MiB with 1.5 GiB of RAM), on an ext4
# named ultar-data (/data); the machine is stopped hard after every step:
#   1 `grossdatei write`   300 MiB go to the disk piece by piece, a second descriptor reads them
#                          while they are written
#   2 `grossdatei verify`  read back after the next start
#   3 `grossdatei append`  the existing file is opened for writing, read through that descriptor
#                          piece by piece, and grows twice at its end (43 MiB, onto a partly
#                          filled last block the second time)
#   4 `verify-append`      size and content after the next start; e2fsck clean, size on disk
#   5 `grossdatei offen`   an append that is never closed: stopped while the descriptor is open
#   6 `verify-append`      the file is what it was, and e2fsck -fn is clean: the blocks of the lost
#                          append were only reserved in memory, never marked used on the disk
#                          (before 11.12.2026 they stayed taken without an owner – device report
#                          HW-3 I2: 193 GiB lost on the Beelink after a large write and a restart)
# Before step 1 the free space starts with 2000 single free blocks (every second of 4000 small
# files removed): the file gets more than 4 × 340 extents, so its extent tree needs depth 2 (index
# blocks between root and leaves). Depth 1 alone ends at about 170 GiB; the Beelink's 193-GiB file
# of HW-8d7b36cb I3 could not be finished.
# Steps 8 and 9 (run before 7): fsync of a file being written piece by piece stores it; after a hard stop
# the fsynced part is the file, the rest is gone, e2fsck is clean (OFFEN-PLAN 3.9 (b)).
# Step 7 writes the 300 MiB again onto a file system of 76 small groups (8 MiB each) and reads the kernel's
# count of block bitmaps its searches for free blocks looked at (/proc/ultar/ext4, printed by grossdatei):
# every piece must start where the last one ended. Before 11.12.2026 every piece walked over all groups the
# file had filled already - 256 bitmaps here instead of 52 (pieces of 32 MiB then, of 1 MiB now); on the Beelink a 180-GiB file read 1440 bitmaps
# before every 32-MiB piece and writing fell from 1.3 GB/s to 80 MB/s (device report HW-5f70e717 I3).
# Steps 11 and 12: a file with holes (200 MiB, 1 MiB of data) is written into its holes, through a mapping and
# across its end; after a hard stop it is that, e2fsck is clean and only what was written takes room.
# Step 16 (run after 2): the pages of the file that was read go before a program is ended at `memory.max`,
# slowed down at `memory.high`, or refused memory because the whole machine is short (OFFEN-PLAN 7.7); and a group
# of 24 MiB reads a file of 40 MiB, which the kernel would hold in memory as a whole.
# Step 17 (run after 16): the file is mapped private while free memory lies in pieces of 2 MiB, as a large program is
# by its loader; its pages are in memory once (before 25.12.2026 ENOMEM, and one copy per mapping).
# Steps 18 and 19 (run after 12): `fallocate` gives a file of 150 MiB its place at once (its extents say that nothing was
# written), it takes what is written into it, and after a hard stop it is that and e2fsck is clean (`platztest`; before
# 26.12.2026 ENOSYS). Step 20 (run after 14): the same on an ext3, where the zeros are written.
# Steps 13 to 15: the same on an ext3, whose files have no extents (3.9): written, read back, grown, holes
# written, e2fsck clean after every hard stop. Before 24.12.2026 a file written there got extents – damage to
# e2fsck, which clears such a file –, nothing new could be made, and opening a large one for writing was EFBIG.
# TEIL=platz: steps 18 to 20 alone.
# Needs: mke2fs, debugfs, e2fsck, python3, the image from `IMG=1 scripts/build-kern.sh`.
set -euo pipefail
cd "$(dirname "$0")/../.."
D="$(mktemp)"; DISK="$(mktemp)"; LOGS="$(mktemp -d)"; trap 'rm -rf "$D" "$DISK" "$LOGS"' EXIT
GROWN=359663579   # 300 MiB + 40 MiB + 1234 + 3 MiB + 777
mke2fs -q -t ext4 "$D" 700M
head -c 4096 /dev/urandom > "$LOGS/one"
{ echo "mkdir /frag"; echo "cd /frag"; for i in $(seq 0 3999); do echo "write $LOGS/one f$i"; done
  for i in $(seq 0 2 3999); do echo "rm f$i"; done; } > "$LOGS/frag.cmd"
debugfs -w -f "$LOGS/frag.cmd" "$D" >/dev/null 2>&1
e2fsck -fn "$D" >/dev/null 2>&1 || { echo "FAIL  GROSSDATEI (the prepared file system is not clean)"; exit 1; }
python3 tools/kern-test/gptimg.py "$DISK" "ultar-data:linux:$D"
run() { # log, command, [text that ends the run instead of the prompt]
  QARGS="-drive file=$DISK,if=none,id=c,format=raw -device virtio-blk-pci,drive=c" SMP="${SMP:-2}" MEM=1536 WAIT="${WAIT:-600}" UNTIL="${3:-PROMPT}" \
    timeout 900 python3 tools/kern-test/qtest.py "${IMG:-out/ultar-kern-esp.img}" "$2" > "$LOGS/$1" 2>&1 || true
}
fail=0
step() { # log, command, expected line, name, [text that ends the run]
  run "$1" "$2" "${5:-}"
  grep -aq "$3" "$LOGS/$1" || { echo "FAIL  GROSSDATEI ($4)"; grep -a "GROSSDATEI\|PLATZTEST: F\|\[fs\]\|FEHLER" "$LOGS/$1" | tail -20; fail=1; }
}
from_disk() { # the partition as the hard stop left it; its journal first, as at every mount (7.35 a)
  dd if="$DISK" of="$D" bs=512 skip=2048 count=$(( $(stat -c %s "$D") / 512 )) conv=notrunc status=none
  e2fsck -y -E journal_only "$D" >/dev/null 2>&1 || true
}
whole() { from_disk; e2fsck -fn "$D" >"$LOGS/fsck" 2>&1 || { echo "FAIL  e2fsck of the ext3 after $1"; tail -12 "$LOGS/fsck"; fail=1; }; }
# 18, 19: blocks that get their place without being written, on the ext4 in $D
places() {
  step 18 "/bin/platztest anlegen /data" "PLATZTEST: ANGELEGT" "fallocate"
  grep -a "PLATZTEST: FAIL\|PLATZTEST: fallocate" "$LOGS/18" || true
  from_disk
  e2fsck -fn "$D" >"$LOGS/fsck" 2>&1 || { echo "FAIL  e2fsck after fallocate"; tail -12 "$LOGS/fsck"; fail=1; }
  debugfs -R "ex /platz-leer" "$D" 2>/dev/null | grep -q Uninit || { echo "FAIL  /platz-leer has no extents without content"; debugfs -R "ex /platz-leer" "$D" 2>&1 | head -5; fail=1; }
  step 19 "/bin/platztest pruefen /data" "PLATZTEST: ALLES OK" "the file of fallocate after the hard stop"
  from_disk
  e2fsck -fn "$D" >"$LOGS/fsck" 2>&1 || { echo "FAIL  e2fsck after the file of fallocate was removed"; tail -12 "$LOGS/fsck"; fail=1; }
}
# 20: the same on the ext3 in $D, where the zeros are written
places_ext3() {
  step 20 "/bin/busybox sh -c '/bin/platztest anlegen /data langsam && /bin/platztest pruefen /data'" "PLATZTEST: ALLES OK" "fallocate on an ext3"
  whole "fallocate"
}
if [ "${TEIL:-}" = platz ]; then # only that, on an empty ext4 and an empty ext3
  truncate -s 0 "$D"; mke2fs -q -t ext4 "$D" 300M
  python3 tools/kern-test/gptimg.py "$DISK" "ultar-data:linux:$D"
  places
  truncate -s 0 "$D"; mke2fs -q -t ext3 "$D" 400M
  python3 tools/kern-test/gptimg.py "$DISK" "ultar-data:linux:$D"
  places_ext3
  [ "$fail" = 0 ] && echo "ok    GROSSDATEI: PLATZ OK"
  exit "$fail"
fi
# what rename answers, in memory; on the ext4 the same is part of step 1
step 0 "/bin/grossdatei names /tmp" "GROSSDATEI: NAMEN OK" "names in memory"
# a descriptor, a mapping and a lock stand for the file, whatever its name is by then: on the ext4 (in memory: ci.sh)
# (then `sync`: files removed right before the hard stop would come back and keep the single free blocks)
step 0b "/bin/busybox sh -c '/bin/fdtest datei /data; /bin/busybox sync'" "FDTEST: ALLES OK" "files behind descriptors, mappings and locks"
# what stands behind a name after 300 changes, asked for outside and in a cell, half way without memory (3.34)
step 0d "/bin/busybox sh -c '/bin/fdtest namen /data knapp; /bin/busybox sync'" "FDTEST: ALLES OK" "names in two views of a folder"
# the numbers of the task manager: load per processor, what the disks move per disk, process and group (11.22)
step 0c "/bin/busybox sh -c '/bin/messtest /data; /bin/busybox sync'" "MESSTEST: ALLES OK" "load per processor, bytes per disk, process and group"
step 1 "/bin/grossdatei write /data" "GROSSDATEI: GESCHRIEBEN" "write"
step 2 "/bin/grossdatei verify /data" "GROSSDATEI: ALLES OK" "verify after the hard stop"
step 16 "/bin/grossdatei knapp /data" "GROSSDATEI: KNAPP OK" "its pages go when memory is short"
step 17 "/bin/grossdatei privat /data" "GROSSDATEI: PRIVAT OK" "mapped private while free memory lies in pieces"
step 3 "/bin/grossdatei append /data" "GROSSDATEI: ANGEHAENGT" "read and append to the existing file"
step 4 "/bin/grossdatei verify-append /data" "GROSSDATEI: ALLES OK" "verify the grown file after the hard stop"
from_disk
e2fsck -fn "$D" >/dev/null 2>&1 || { echo "FAIL  e2fsck after the appends and the hard stop"; e2fsck -fn "$D" 2>&1 | tail -12; fail=1; }
debugfs -R "stat /gross" "$D" 2>/dev/null | grep -q "Size: $GROWN" || { echo "FAIL  /gross does not have $GROWN bytes on disk"; fail=1; }
debugfs -R "ex /gross" "$D" 2>/dev/null > "$LOGS/ex"
grep -qE '^ *0/ *2 ' "$LOGS/ex" || { echo "FAIL  /gross has no extent tree of depth 2 ($(grep -c . "$LOGS/ex") lines)"; head -5 "$LOGS/ex"; fail=1; }
step 5 "/bin/grossdatei offen /data" "GROSSDATEI: OFFEN" "append left open" "GROSSDATEI: OFFEN"
step 6 "/bin/grossdatei verify-append /data" "GROSSDATEI: ALLES OK" "the file after an append that was never closed"
from_disk
debugfs -R "stat /gross" "$D" 2>/dev/null | grep -q "Size: $GROWN" || { echo "FAIL  /gross changed its size through the unfinished append"; fail=1; }
# the lost pieces were never marked used on the disk: nothing to repair
e2fsck -fn "$D" >"$LOGS/fsck" 2>&1 || { echo "FAIL  e2fsck after the unfinished append (blocks left taken without an owner?)"; tail -12 "$LOGS/fsck"; fail=1; }
# 8: fsync of a file written piece by piece stores it (OFFEN-PLAN 3.9 (b)): what was fsynced is on the disk
# after the hard stop, what came after it is not, and e2fsck is clean (before 21.12.2026 fsync stored nothing)
SYNCED=$((GROWN + 52428855))   # + ADD_OPEN of grossdatei.c
step 8 "/bin/grossdatei sync /data" "GROSSDATEI: SYNCHRON" "fsync while written piece by piece" "GROSSDATEI: SYNCHRON"
from_disk
debugfs -R "stat /gross" "$D" 2>/dev/null | grep -q "Size: $SYNCED" || { echo "FAIL  /gross does not have the $SYNCED bytes fsync stored"; fail=1; }
e2fsck -fn "$D" >"$LOGS/fsck" 2>&1 || { echo "FAIL  e2fsck after fsync and the hard stop"; tail -12 "$LOGS/fsck"; fail=1; }
step 9 "/bin/grossdatei verify-sync /data" "GROSSDATEI: ALLES OK" "the file fsync stored, read back after the hard stop"
# 10: a large file removed or replaced while it is read stays what the reader opened: its blocks go to nobody
# else before (before 23.12.2026 the reader saw what the next file had written into them). And before it goes it
# is opened with O_TRUNC, which must not read it
step 10 "/bin/busybox sh -c '/bin/grossdatei neu /data && rm /data/gross && /bin/grossdatei held /data'" "GROSSDATEI: GEHALTEN OK" "emptied by O_TRUNC, read while it is removed or replaced"
from_disk
e2fsck -fn "$D" >"$LOGS/fsck" 2>&1 || { echo "FAIL  e2fsck after files removed while they were read"; tail -12 "$LOGS/fsck"; fail=1; }
# 7: many groups - the search for free blocks does not walk over the file's own full groups again
truncate -s 0 "$D"; mke2fs -q -t ext4 -g 2048 "$D" 600M
dumpe2fs -h "$D" 2>/dev/null | grep -q meta_bg && { echo "FAIL  GROSSDATEI (mke2fs chose meta_bg for the small groups: this step counts bitmaps of the classic layout)"; fail=1; }
python3 tools/kern-test/gptimg.py "$DISK" "ultar-data:linux:$D"
step 7 "/bin/grossdatei write /data" "GROSSDATEI: GESCHRIEBEN" "write onto 76 small groups"
BITMAPS=$(grep -a "GROSSDATEI: zuteilung" "$LOGS/7" | sed -n 's/.* bitmaps \([0-9]*\).*/\1/p' | tail -1)
CALLS=$(grep -a "GROSSDATEI: zuteilung" "$LOGS/7" | sed -n 's/.* aufrufe \([0-9]*\).*/\1/p' | tail -1)
# one bitmap per piece, and the next one where a group ends (38 of them are filled): never the ones before
if [ -z "$BITMAPS" ] || [ "$BITMAPS" -gt $((CALLS + 76)) ]; then
  echo "FAIL  GROSSDATEI (${CALLS:-?} searches for free blocks looked at ${BITMAPS:-no counted} block bitmaps for 300 MiB in 38 groups, at most 76 more than searches expected)"; fail=1
fi
from_disk
e2fsck -fn "$D" >/dev/null 2>&1 || { echo "FAIL  e2fsck after the write onto small groups"; e2fsck -fn "$D" 2>&1 | tail -12; fail=1; }
# 11, 12: a file with holes (before 24.12.2026 opening it for writing gave EFBIG)
mkdir "$LOGS/src"
python3 - "$LOGS/src/luecken" <<'PY'
import struct, sys
at, size, mib = 100 << 20, 200 << 20, 1 << 20
with open(sys.argv[1], "wb") as f:
    f.truncate(size)
    f.seek(at)
    # the content grossdatei.c expects there (gen)
    f.write(b"".join(struct.pack("<Q", (((at // mib) << 32 | i) * 0x9E3779B97F4A7C15) & (1 << 64) - 1) for i in range(mib // 8)))
PY
truncate -s 0 "$D"; mke2fs -q -t ext4 -d "$LOGS/src" "$D" 300M
python3 tools/kern-test/gptimg.py "$DISK" "ultar-data:linux:$D"
step 11 "/bin/grossdatei luecken /data" "GROSSDATEI: LUECKEN OK" "write into the holes of a file"
step 12 "/bin/grossdatei verify-luecken /data" "GROSSDATEI: LUECKEN OK" "the file with holes after the hard stop"
from_disk
e2fsck -fn "$D" >"$LOGS/fsck" 2>&1 || { echo "FAIL  e2fsck after writing into holes"; tail -12 "$LOGS/fsck"; fail=1; }
SECTORS=$(debugfs -R "stat /luecken" "$D" 2>/dev/null | sed -n 's/.*Blockcount: \([0-9]*\).*/\1/p')
if [ -z "$SECTORS" ] || [ "$SECTORS" -gt 8192 ]; then echo "FAIL  the holes were filled (${SECTORS:-?} sectors, at most 8192 expected)"; fail=1; fi
places
# 13 to 15: an ext3
truncate -s 0 "$D"; mke2fs -q -t ext3 -d "$LOGS/src" "$D" 700M
python3 tools/kern-test/gptimg.py "$DISK" "ultar-data:linux:$D"
step 13 "/bin/busybox sh -c '/bin/fdtest datei /data; /bin/fdtest namen /data; /bin/grossdatei write /data'" "GROSSDATEI: GESCHRIEBEN" "write onto an ext3"
[ "$(grep -ac "FDTEST: ALLES OK" "$LOGS/13")" = 2 ] || { echo "FAIL  GROSSDATEI (files behind descriptors, mappings, locks and names on an ext3)"; grep -a "FEHLER" "$LOGS/13"; fail=1; }
whole "the write"
step 14 "/bin/busybox sh -c '/bin/grossdatei verify /data && /bin/grossdatei append /data'" "GROSSDATEI: ANGEHAENGT" "read back and grown on an ext3"
whole "the appends"
debugfs -R "stat /gross" "$D" 2>/dev/null >"$LOGS/stat"
grep -q "Size: $GROWN" "$LOGS/stat" && grep -q "Flags: 0x0" "$LOGS/stat" || { echo "FAIL  /gross on the ext3: not $GROWN bytes, or with extents"; head -5 "$LOGS/stat"; fail=1; }
places_ext3
step 15 "/bin/busybox sh -c '/bin/grossdatei verify-append /data && /bin/grossdatei luecken /data && rm /data/gross && /bin/grossdatei held /data'" "GROSSDATEI: GEHALTEN OK" "holes and readers on an ext3"
whole "holes and removed files"
cat "$LOGS"/[1-9] "$LOGS"/1[0-5] "$LOGS"/1[89] "$LOGS"/20 | grep -aqiE "kernel panic|PANIK" && { echo "FAIL  kernel panic"; fail=1; }
[ "$fail" = 0 ] || { tail -20 "$LOGS/1"; exit 1; }
echo "ok    GROSSDATEI: ALLES OK (300 MiB written piece by piece with a 64 MiB memory limit and read while written; the existing file read and grown by 43 MiB through a writing descriptor; over 2000 extents in a tree of depth 2; read back after hard stops; mapped private while free memory lies in pieces, its pages in memory once; an append left open changes nothing and leaves no block taken; a file removed or replaced while it is read stays what its reader opened; holes of a file written, $SECTORS sectors in use; a file of 150 MiB that got its place without being written; all of it on an ext3 too; e2fsck clean; onto 76 small groups $CALLS searches for free blocks looked at $BITMAPS bitmaps)"
