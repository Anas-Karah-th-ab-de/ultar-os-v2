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
# Needs: mke2fs, debugfs, e2fsck, python3, the image from `IMG=1 scripts/build-kern.sh`.
set -euo pipefail
cd "$(dirname "$0")/../.."
D="$(mktemp)"; DISK="$(mktemp)"; LOGS="$(mktemp -d)"; trap 'rm -rf "$D" "$DISK" "$LOGS"' EXIT
GROWN=359663579   # 300 MiB + 40 MiB + 1234 + 3 MiB + 777
mke2fs -q -t ext4 "$D" 700M
python3 tools/kern-test/gptimg.py "$DISK" "ultar-data:linux:$D"
run() { # log, command, [text that ends the run instead of the prompt]
  QARGS="-drive file=$DISK,if=none,id=c,format=raw -device virtio-blk-pci,drive=c" SMP="${SMP:-2}" MEM=1536 WAIT="${WAIT:-600}" UNTIL="${3:-PROMPT}" \
    timeout 900 python3 tools/kern-test/qtest.py out/ultar-kern-esp.img "$2" > "$LOGS/$1" 2>&1 || true
}
fail=0
step() { # log, command, expected line, name, [text that ends the run]
  run "$1" "$2" "${5:-}"
  grep -aq "$3" "$LOGS/$1" || { echo "FAIL  GROSSDATEI ($4)"; grep -a "GROSSDATEI\|\[fs\]" "$LOGS/$1" | tail -12; fail=1; }
}
from_disk() { dd if="$DISK" of="$D" bs=512 skip=2048 count=$(( $(stat -c %s "$D") / 512 )) conv=notrunc status=none; }
step 1 "/bin/grossdatei write /data" "GROSSDATEI: GESCHRIEBEN" "write"
step 2 "/bin/grossdatei verify /data" "GROSSDATEI: ALLES OK" "verify after the hard stop"
step 3 "/bin/grossdatei append /data" "GROSSDATEI: ANGEHAENGT" "read and append to the existing file"
step 4 "/bin/grossdatei verify-append /data" "GROSSDATEI: ALLES OK" "verify the grown file after the hard stop"
from_disk
e2fsck -fn "$D" >/dev/null 2>&1 || { echo "FAIL  e2fsck after the appends and the hard stop"; e2fsck -fn "$D" 2>&1 | tail -12; fail=1; }
debugfs -R "stat /gross" "$D" 2>/dev/null | grep -q "Size: $GROWN" || { echo "FAIL  /gross does not have $GROWN bytes on disk"; fail=1; }
step 5 "/bin/grossdatei offen /data" "GROSSDATEI: OFFEN" "append left open" "GROSSDATEI: OFFEN"
step 6 "/bin/grossdatei verify-append /data" "GROSSDATEI: ALLES OK" "the file after an append that was never closed"
from_disk
debugfs -R "stat /gross" "$D" 2>/dev/null | grep -q "Size: $GROWN" || { echo "FAIL  /gross changed its size through the unfinished append"; fail=1; }
# the lost pieces were never marked used on the disk: nothing to repair
e2fsck -fn "$D" >"$LOGS/fsck" 2>&1 || { echo "FAIL  e2fsck after the unfinished append (blocks left taken without an owner?)"; tail -12 "$LOGS/fsck"; fail=1; }
cat "$LOGS"/[1-6] | grep -aqiE "kernel panic|PANIK" && { echo "FAIL  kernel panic"; fail=1; }
[ "$fail" = 0 ] || { tail -20 "$LOGS/1"; exit 1; }
echo "ok    GROSSDATEI: ALLES OK (300 MiB written piece by piece with a 64 MiB memory limit and read while written; the existing file read and grown by 43 MiB through a writing descriptor; read back after hard stops; an append left open changes nothing and leaves no block taken; e2fsck clean)"
