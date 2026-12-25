#!/usr/bin/env bash
# Disks of other systems (OFFEN 9.10): boots the kernel with two more disks, one with an NTFS partition
# (made by mkntfs, filled through ntfs-3g) and one with an exFAT partition (mkfs.exfat, filled through the
# Linux exfat driver), and checks that the kernel mounts both read-only below /media and that folders
# (also with an Arabic name), a small file and a file of several MiB read back byte for byte, and one of 2.2 GiB
# (more than the kernel ever read whole, and more than the machine has memory; OFFEN-PLAN 9.10a). The two
# disks are named by their place (vdb, vdc): a root without a /media folder of its own does not list it.
# Nothing is written on them, and everything a program may ask says so: statfs, fstatfs, access, /proc/mounts, the attempt
# (`fdtest nurlesen`; until 25.12.2026 statfs did not, and the backup offered such disks as places).
# Needs: root (loop mounts), mkntfs + ntfs-3g, mkfs.exfat, python3, the image from `IMG=1 scripts/build-kern.sh`.
set -euo pipefail
cd "$(dirname "$0")/../.."
T="$(mktemp -d)"; LOG="${ELOG:-$T/log}"; trap 'umount "$T/m" 2>/dev/null || true; rm -rf "$T"' EXIT
mkdir -p "$T/m"
# 5 MiB of a pattern that differs block by block, so that a wrong cluster shows
python3 -c "import sys; sys.stdout.buffer.write(b''.join(b'%07d\n' % i for i in range(655360)))" > "$T/gross.bin"
SUM="$(md5sum < "$T/gross.bin" | cut -d' ' -f1)"
# 2.2 GiB: numbers every 64 KiB, the rest zeros (quick to make, a wrong place still shows)
python3 - "$T/riesig.bin" <<'PY'
import sys
with open(sys.argv[1], "wb") as f:
    size = 2252 << 20
    f.truncate(size + 123)
    for o in range(0, size, 65536):
        f.seek(o); f.write(b"%015d\n" % o)
    f.seek(size + 100); f.write(b"ganz am ende")
PY
RIESIG="$(md5sum < "$T/riesig.bin" | cut -d' ' -f1)"
AB547="$(tail -c +548 "$T/riesig.bin" | md5sum | cut -d' ' -f1)"
fill() { # <image> <mount type> <text>
  mount -t "$2" -o loop "$1" "$T/m"
  printf '%s\n' "$3" > "$T/m/hallo.txt"
  mkdir -p "$T/m/صور/tief"; printf 'tief unten\n' > "$T/m/صور/tief/datei.txt"
  cp "$T/gross.bin" "$T/m/gross.bin"
  cp "$T/riesig.bin" "$T/m/riesig.bin"
  sync; umount "$T/m"
}
truncate -s 2400M "$T/ntfs.img";  mkntfs -q -F -L WINDATEN "$T/ntfs.img";  fill "$T/ntfs.img" ntfs-3g "Hallo von NTFS"
truncate -s 2400M "$T/exfat.img"; mkfs.exfat -L STICK "$T/exfat.img" >/dev/null; fill "$T/exfat.img" exfat "Hallo von exFAT"
# each file system as the one partition (at 1 MiB) of a GPT disk, as on a real drive
gpt() { python3 - "$1" "$2" "$3" <<'PY'
import struct, sys, uuid, zlib
import os, shutil
part, disk, name = sys.argv[1], sys.argv[2], sys.argv[3]
first, n = 2048, os.path.getsize(part) // 512
last_usable = first + n - 1; total = last_usable + 1 + 33
ent = struct.pack("<16s16sQQQ72s", uuid.UUID("ebd0a0a2-b9e5-4433-87c0-68b6b72699c7").bytes_le, uuid.uuid4().bytes_le,
                  first, last_usable, 0, name.encode("utf-16-le")).ljust(128, b"\0")
table = ent.ljust(128 * 128, b"\0")
def header(cur, alt, tbl):
    h = struct.pack("<8sIIIIQQQQ16sQIII", b"EFI PART", 0x10000, 92, 0, 0, cur, alt, 34, last_usable,
                    uuid.uuid4().bytes_le, tbl, 128, 128, zlib.crc32(table))
    return (h[:16] + struct.pack("<I", zlib.crc32(h)) + h[20:]).ljust(512, b"\0")
mbr = bytearray(512); mbr[446:462] = struct.pack("<BBBBBBBBII", 0, 0, 2, 0, 0xEE, 0xFF, 0xFF, 0xFF, 1, min(total - 1, 0xFFFFFFFF)); mbr[510:] = b"\x55\xaa"
with open(disk, "wb") as f:
    f.write(bytes(mbr) + header(1, total - 1, 2) + table)
    f.seek(first * 512)
    with open(part, "rb") as p:
        shutil.copyfileobj(p, f, 1 << 20)
    f.seek((total - 33) * 512); f.write(table + header(total - 1, 1, total - 33))
PY
}
gpt "$T/ntfs.img" "$T/ntfs.disk" windaten; gpt "$T/exfat.img" "$T/exfat.disk" stick
SH='for d in /media/vdb-2048 /media/vdc-2048; do echo "ORT $d"; ls "$d"; echo "TEXT $(cat "$d/hallo.txt")"; echo "TIEF $(cat "$d/صور/tief/datei.txt")"; echo "GROSS $(wc -c < "$d/gross.bin") $(md5sum < "$d/gross.bin")"; echo "RIESIG $(wc -c < "$d/riesig.bin") $(md5sum < "$d/riesig.bin")"; echo "ENDE $(tail -c 23 "$d/riesig.bin" | cut -c1-12)"; rm -f /tmp/x; done; echo FERTIG'
# the same file read by a group of 64 MiB, less than a quarter of the free memory: as the update service reads a bundle off
# a stick (device G1, 23.12.2026: it ended with a storage error after 84 MiB, the pages read were never given back). Read on from byte 547, as behind the bundle's header:
# every read starts in a page the one before has fetched; 64 KiB at a time
G=/sys/fs/cgroup/apps/knapp
SH2="mkdir $G; echo 64M > $G/memory.max; for d in /media/vdb-2048 /media/vdc-2048; do echo \"KNAPP \$(/bin/busybox sh -c \"echo 0 > $G/cgroup.procs; (dd bs=547 count=1 of=/dev/null; dd bs=65536) 2>/dev/null < \$d/riesig.bin | md5sum\")\"; done; echo \"GRENZE \$(cat $G/memory.max)\"; echo \"SPITZE \$(cat $G/memory.peak)\"; echo FERTIG"
QARGS="-drive file=$T/ntfs.disk,if=none,id=c,format=raw -device virtio-blk-pci,drive=c -drive file=$T/exfat.disk,if=none,id=e,format=raw -device virtio-blk-pci,drive=e" \
  SMP="${SMP:-2}" WAIT="${WAIT:-400}" timeout 900 python3 tools/kern-test/qtest.py "${IMG:-out/ultar-kern-esp.img}" \
  "cat /proc/mounts" "/bin/busybox sh -c 'for d in /media/vdb-2048 /media/vdc-2048; do /bin/fdtest nurlesen \$d && echo NURLESEN \$d; done'" \
  "/bin/busybox sh -c '$SH'" "/bin/busybox sh -c '$SH2'" > "$LOG" 2>&1 || true
fail=0
check() { grep -aq "$1" "$LOG" || { echo "FAIL  $2"; fail=1; }; }
check '\[fs\] NTFS "WINDATEN"' "the kernel did not mount the NTFS partition"
check '\[fs\] exFAT "STICK"' "the kernel did not mount the exFAT partition"
check " ntfs ro 0 0" "/proc/mounts does not list the NTFS mount (read only)"
check " exfat ro 0 0" "/proc/mounts does not list the exFAT mount (read only)"
[ "$(grep -ac "^NURLESEN /media/vd" "$LOG")" = 2 ] || { echo "FAIL  not everything says that the two disks are only read"; grep -a "^FEHLER" "$LOG" | head -20; fail=1; }
check "TEXT Hallo von NTFS" "a small file on NTFS"
check "TEXT Hallo von exFAT" "a small file on exFAT"
[ "$(grep -ac "TIEF tief unten" "$LOG")" -ge 2 ] || { echo "FAIL  a file below an Arabic folder name (both disks)"; fail=1; }
[ "$(grep -ac "GROSS 5242880 $SUM" "$LOG")" -ge 2 ] || { echo "FAIL  the 5 MiB file does not read back byte for byte (both disks)"; fail=1; }
[ "$(grep -ac "RIESIG 2361393275 $RIESIG" "$LOG")" -ge 2 ] || { echo "FAIL  the 2.2 GiB file does not read back byte for byte (both disks)"; grep -a "RIESIG" "$LOG"; fail=1; }
[ "$(grep -ac "ENDE ganz am ende" "$LOG")" -ge 2 ] || { echo "FAIL  the end of the 2.2 GiB file (both disks)"; fail=1; }
check "GRENZE 67108864" "the group of 64 MiB was not made"
[ "$(grep -ac "KNAPP $AB547" "$LOG")" -ge 2 ] || { echo "FAIL  a reader with 64 MiB does not get through the 2.2 GiB file (both disks)"; grep -a "KNAPP" "$LOG"; fail=1; }
# and leaves the group room for what it does with the bytes: the update service filled its 96 MiB with pages read and could
# not write any more, although the reading itself went on
PEAK="$(grep -ao '^SPITZE [0-9]*' "$LOG" | tail -1 | cut -d' ' -f2)"
[ "${PEAK:-67108864}" -lt 50331648 ] || { echo "FAIL  the reader fills its group of 64 MiB (peak ${PEAK:-unknown})"; fail=1; }
if grep -aqiE "kernel panic|PANIK" "$LOG"; then echo "FAIL  kernel panic"; fail=1; fi
[ $fail = 0 ] && echo "FREMD-PLATTEN: ALLES OK" || { echo "--- log (end) ---"; tail -40 "$LOG"; }
exit $fail
