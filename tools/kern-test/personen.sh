#!/usr/bin/env bash
# One person at a time (OFFEN-PLAN 1.6): a power cut in the middle of a change of persons. The launcher of the device
# (shipped service file, rules and configuration) exchanges the files, the apps' data and the rights of two people on an
# ext4 data disk of the Ultar kernel; QEMU logs every write and every flush of a drive with a volatile cache
# (blklogwrites). personen.py builds the states a power cut can leave – any selection of what was not flushed –, and on
# each of them the launcher starts (launchtest --nachsehen, on this computer): exactly one person's things lie in place,
# whole, the other's are put away, whole, and each gets their own after that. One state from the middle of a change is
# started again on the Ultar kernel. (Two people without a power cut, `kill -9` of the launcher: launcher-e2e.sh.)
# In both runs an ended app has left a socket among its files: it lies in the memory of the kernel, not on the disk, and goes
# along with the folder it is in (until 25.12.2026 such a folder did not move, and the second person could not sign in).
# ZUSTAENDE=80: number of states. IMG=<esp image> to use a built kernel image; GATE_BIN=<folder> (vorbau.sh programme).
# Needs: mke2fs, debugfs, e2fsck, mkfs.vfat, mtools, python3, QEMU with blklogwrites.
set -euo pipefail
cd "$(dirname "$0")/../.."
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
fail() {
  echo "FAIL  PERSONEN: $1"
  # (then the rest of a message of several lines)
  [ -z "${2:-}" ] || { grep -aE "PERSONEN|ultar-init|refused|PANIK" "$2" | tail -30; grep -aA40 "[A-Z]: FEHLER" "$2" | tail -n +2; }
  exit 1
}
IMG=${IMG:-out/ultar-kern-esp.img}
[ -f "$IMG" ] || IMG=1 bash scripts/build-kern.sh >/dev/null
source tools/kern-test/gate-bin.sh
gate_bin PERSONEN "${CARGO_TARGET_DIR:-target}" -p ultar-init -p ultar-busd -p ultar-logd -p ultar-launcher --bins --example launchtest
PRUEFER=$BIN/examples/launchtest
truncate -s 256M "$W/esp.img"; mkfs.vfat -F 32 -n ULTAR-KERN "$W/esp.img" >/dev/null
mkdir "$W/inhalt"; mcopy -s -n -i "$IMG" "::/*" "$W/inhalt/"; mcopy -s -i "$W/esp.img" "$W/inhalt"/* ::/
for p in ultar-init ultar-busd ultar-logd ultar-launcher ultar-launcher-testapp examples/launchtest; do
  cp "$BIN/$p" "$W/${p##*/}"; strip "$W/${p##*/}" 2>/dev/null || true; mcopy -o -i "$W/esp.img" "$W/${p##*/}" ::/bin/
done
mke2fs -q -t ext4 "$W/data.ext4" 96M
python3 tools/kern-test/gptimg.py "$W/platte.img" "ultar-data:linux:$W/data.ext4" >/dev/null

# <log> <drive arguments>: the launcher on /data/lt, once
lauf() {
  QARGS="$2 -device nvme,drive=c,serial=personen" SMP=${SMP:-2} MEM=1024 WAIT=${WAIT:-600} timeout 1200 \
    python3 tools/kern-test/qtest.py "$W/esp.img" "/bin/launchtest --bin /bin --work /tmp/lt --groups --personen /data/lt" >"$1" 2>&1 || true
  if ! grep -aq "^PERSONEN: ALLES OK" "$1" || grep -aqE "kernel panic|PANIK" "$1"; then fail "${1##*/}" "$1"; fi
}
lauf "$W/anlegen.log" "-drive file=$W/platte.img,if=none,id=c,format=raw"
cp "$W/platte.img" "$W/vorher.img"; truncate -s 0 "$W/protokoll"
lauf "$W/wechsel.log" "-blockdev driver=blklogwrites,node-name=c,file.driver=file,file.filename=$W/platte.img,log.driver=file,log.filename=$W/protokoll,log-sector-size=512"
[ "$(grep -ac "^PERSONEN: change .* done" "$W/wechsel.log")" -ge 12 ] || fail "too few changes" "$W/wechsel.log"
python3 tools/kern-test/personen.py "$W/vorher.img" "$W/protokoll" "$W" "$PRUEFER" "${ZUSTAENDE:-80}" || fail "a power cut mixes two people (see above)"
# the device itself starts on a state from the middle of a change, changes again, and is looked at once more
lauf "$W/danach.log" "-drive file=$W/mittendrin.img,if=none,id=c,format=raw"
python3 tools/kern-test/personen.py "$W/mittendrin.img" - "$W" "$PRUEFER" || fail "after the new start"
echo "ok    PERSONEN: ALLES OK (after a power cut at any moment of a change exactly one person's things lie in place, whole; QEMU, NVMe with write cache)"
