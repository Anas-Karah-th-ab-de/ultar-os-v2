#!/usr/bin/env bash
# Disks of other systems (OFFEN 9.10): boots the kernel with two more disks, one with an NTFS partition
# (made by mkntfs, filled through ntfs-3g) and one with an exFAT partition (mkfs.exfat, filled through the
# Linux exfat driver), and checks that the kernel mounts both read-only below /media and that folders
# (also with an Arabic name), a small file and a file of several MiB read back byte for byte. The two
# disks are named by their place (vdb, vdc): a root without a /media folder of its own does not list it.
# Needs: root (loop mounts), mkntfs + ntfs-3g, mkfs.exfat, python3, the image from `IMG=1 scripts/build-kern.sh`.
set -euo pipefail
cd "$(dirname "$0")/../.."
T="$(mktemp -d)"; LOG="${ELOG:-$T/log}"; trap 'umount "$T/m" 2>/dev/null || true; rm -rf "$T"' EXIT
mkdir -p "$T/m"
# 5 MiB of a pattern that differs block by block, so that a wrong cluster shows
python3 -c "import sys; sys.stdout.buffer.write(b''.join(b'%07d\n' % i for i in range(655360)))" > "$T/gross.bin"
SUM="$(md5sum < "$T/gross.bin" | cut -d' ' -f1)"
fill() { # <image> <mount type> <text>
  mount -t "$2" -o loop "$1" "$T/m"
  printf '%s\n' "$3" > "$T/m/hallo.txt"
  mkdir -p "$T/m/صور/tief"; printf 'tief unten\n' > "$T/m/صور/tief/datei.txt"
  cp "$T/gross.bin" "$T/m/gross.bin"
  sync; umount "$T/m"
}
truncate -s 64M "$T/ntfs.img";  mkntfs -q -F -L WINDATEN "$T/ntfs.img";  fill "$T/ntfs.img" ntfs-3g "Hallo von NTFS"
truncate -s 64M "$T/exfat.img"; mkfs.exfat -L STICK "$T/exfat.img" >/dev/null; fill "$T/exfat.img" exfat "Hallo von exFAT"
# each file system as the one partition (at 1 MiB) of a GPT disk, as on a real drive
gpt() { python3 - "$1" "$2" "$3" <<'PY'
import struct, sys, uuid, zlib
part, disk, name = open(sys.argv[1], "rb").read(), sys.argv[2], sys.argv[3]
first, n = 2048, len(part) // 512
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
    f.seek(first * 512); f.write(part)
    f.seek((total - 33) * 512); f.write(table + header(total - 1, 1, total - 33))
PY
}
gpt "$T/ntfs.img" "$T/ntfs.disk" windaten; gpt "$T/exfat.img" "$T/exfat.disk" stick
SH='for d in /media/vdb-2048 /media/vdc-2048; do echo "ORT $d"; ls "$d"; echo "TEXT $(cat "$d/hallo.txt")"; echo "TIEF $(cat "$d/صور/tief/datei.txt")"; echo "GROSS $(wc -c < "$d/gross.bin") $(md5sum < "$d/gross.bin")"; done; echo FERTIG'
QARGS="-drive file=$T/ntfs.disk,if=none,id=c,format=raw -device virtio-blk-pci,drive=c -drive file=$T/exfat.disk,if=none,id=e,format=raw -device virtio-blk-pci,drive=e" \
  SMP="${SMP:-2}" WAIT="${WAIT:-60}" timeout 300 python3 tools/kern-test/qtest.py out/ultar-kern-esp.img \
  "cat /proc/mounts" "/bin/busybox sh -c '$SH'" > "$LOG" 2>&1 || true
fail=0
check() { grep -aq "$1" "$LOG" || { echo "FAIL  $2"; fail=1; }; }
check '\[fs\] NTFS "WINDATEN"' "the kernel did not mount the NTFS partition"
check '\[fs\] exFAT "STICK"' "the kernel did not mount the exFAT partition"
check " ntfs ro 0 0" "/proc/mounts does not list the NTFS mount (read only)"
check " exfat ro 0 0" "/proc/mounts does not list the exFAT mount (read only)"
check "TEXT Hallo von NTFS" "a small file on NTFS"
check "TEXT Hallo von exFAT" "a small file on exFAT"
[ "$(grep -ac "TIEF tief unten" "$LOG")" -ge 2 ] || { echo "FAIL  a file below an Arabic folder name (both disks)"; fail=1; }
[ "$(grep -ac "GROSS 5242880 $SUM" "$LOG")" -ge 2 ] || { echo "FAIL  the 5 MiB file does not read back byte for byte (both disks)"; fail=1; }
if grep -aqiE "kernel panic|PANIK" "$LOG"; then echo "FAIL  kernel panic"; fail=1; fi
[ $fail = 0 ] && echo "FREMD-PLATTEN: ALLES OK" || { echo "--- log (end) ---"; tail -40 "$LOG"; }
exit $fail
