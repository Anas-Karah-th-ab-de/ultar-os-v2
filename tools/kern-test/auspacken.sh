#!/usr/bin/env bash
# A Linux area is unpacked and takes the place of the old one while the power goes, and onto a disk without room (OFFEN-PLAN
# 3.34; kernel src/ofile/late.rs, service component/place.rs). Its new files are not waited for one by one, so this gate
# shows what is there afterwards:
#   1 `--do replace` behind an NVMe controller whose writes and flushes QEMU logs (blklogwrites); auspacken.py builds the
#     states a power cut can leave: in every one the old area is there or the whole new one, and e2fsck finds nothing
#   2 the next start on such states: `--do start` does what the service does first – the area is there, nothing of the
#     other is left –, then `--do between` the same for a cut between the two renames
#   3 `--do room`: no room for the new area, whatever does not fit; that is said, the old one stays, the room comes back;
#     `--do rest`: what an aborted unpacking left goes from a disk that is full to the last block, at the next start and
#     before the next installation; `--do refused`: a disk that became read-only is no damaged component. The last two and
#     a replacement as the service's own user (`--as-service`), which on a device is not root
# FILES=1200: files of an area. ZUSTAENDE=60: number of states. KERN_ESP=<image>: another kernel. BLOCK=4096: bytes of a
# block, as on a device (left to mke2fs, a small disk got 1024 on one computer of the CI and 4096 on the others).
# Needs: mke2fs, e2fsck, debugfs, python3, QEMU with blklogwrites, the image from `IMG=1 scripts/build-kern.sh`.
# Verdict: AUSPACKEN: ALLES OK.
set -euo pipefail
cd "$(dirname "$0")/../.."
W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT
trap 'echo "FAIL  auspacken.sh line $LINENO: $BASH_COMMAND (rc $?)"' ERR
source tools/kern-test/gate-bin.sh; gate_bin AUSPACKEN "${CARGO_TARGET_DIR:-target}" -p ultar-foreign --bin ultar-foreign --example componenttest
FILES="${FILES:-1200}"
cp "${KERN_ESP:-out/ultar-kern-esp.img}" "$W/esp.img"
mdel -i "$W/esp.img" ::/bin/ultar-compositor-testclient 2>/dev/null || true
for b in ultar-foreign examples/componenttest; do
  cp "$BIN/$b" "$W/programm"; strip "$W/programm" 2>/dev/null || true
  mcopy -o -i "$W/esp.img" "$W/programm" "::/bin/$(basename "$b")"
done
disk() { # <image> <MiB>: a disk with an empty /data
  rm -f "$W/daten.img"; mke2fs -q -t ext4 -b "${BLOCK:-4096}" -m 0 "$W/daten.img" "$2M"
  python3 tools/kern-test/gptimg.py "$1" "ultar-data:linux:$W/daten.img"
}
clean() { # <image>: its file system, the journal replayed, is without a finding
  dd if="$1" of="$W/daten.img" bs=1M skip=1 count=$(($(stat -c %s "$1") / 1048576 - 2)) status=none
  e2fsck -y -E journal_only "$W/daten.img" >/dev/null 2>&1 || [ $? = 1 ]
  e2fsck -fn "$W/daten.img" > "$W/fsck" 2>&1 || { echo "FAIL  e2fsck after $2"; tail -20 "$W/fsck"; exit 1; }
}
run() { # <log> <the disk as QEMU's words> <what>…: componenttest on it, one start
  local log="$W/$1" platte=$2 was; shift 2
  local befehle=(); for was in "$@"; do befehle+=("/bin/componenttest --helper /bin/ultar-foreign --files $FILES --do $was"); done
  QARGS="$platte -device nvme,drive=c,serial=auspacken" SMP=2 MEM=1536 WAIT="${WAIT:-900}" timeout 2400 \
    python3 tools/kern-test/qtest.py "$W/esp.img" "${befehle[@]}" > "$log" 2>&1 || true
  grep -aE "^COMPONENT|^foreign:" "$log" | tr -d '\r' | sed 's/^/      /'
  ! grep -aqiE "kernel panic|PANIK" "$log" && [ "$(grep -ac "^COMPONENT: ALLES OK" "$log")" = $# ] \
    || { echo "FAIL  AUSPACKEN: $*"; tr -d '\r' < "$log" | grep -avE '^\s*$' | tail -25; exit 1; }
}
# 1
disk "$W/disk.img" 160; cp "$W/disk.img" "$W/vorher.img"; truncate -s 0 "$W/log.img"
run log1 "-blockdev driver=blklogwrites,node-name=c,file.driver=file,file.filename=$W/disk.img,log.driver=file,log.filename=$W/log.img,log-sector-size=512" replace
clean "$W/disk.img" "the run"
python3 tools/kern-test/auspacken.py "$W/vorher.img" "$W/log.img" "$W" "$FILES" "${ZUSTAENDE:-60}" || { echo "FAIL  AUSPACKEN: the states after a power cut"; exit 1; }
rm -f "$W/log.img" "$W/fest.img" "$W/zustand.img"
# 2
for z in mitten zwischen danach; do
  [ "$z" != zwischen ] || [ -e "$W/$z.img" ] || continue
  run log2 "-drive file=$W/$z.img,if=none,id=c,format=raw" start between
  clean "$W/$z.img" "the start on $z"
done
# 3
disk "$W/voll.img" 48
run log3 "-drive file=$W/voll.img,if=none,id=c,format=raw" room "replace --as-service" "rest --as-service" "refused --as-service"
clean "$W/voll.img" "the disk without room"
echo "AUSPACKEN: ALLES OK (after every cut the old area or the whole new one, both starts, a disk without room, leftovers)"
