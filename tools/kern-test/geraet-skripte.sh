#!/usr/bin/env bash
# The scripts a person runs on a device, first in the emulator (OFFEN-PLAN 3.9, 7.35, 9.9d, 9.10d): geraet-platte.sh with an
# empty data disk and a minute of constant load, geraet-stick.sh with a stick that carries the marker – and beside it one that
# does not, which stays as it is, byte for byte. A script that is wrong costs a trip to the machine. On the host then: e2fsck of
# the data disk, fsck of the stick, the marker is on it again. First what reads the protocol of a remote test (3.25).
# Needs: mke2fs, e2fsck, mkfs.fat, fsck.fat, mtools, gcc (static), python3, the image from `IMG=1 scripts/build-kern.sh`.
# FORMATIEREN=<static example `formatieren`>: not built here.
set -uo pipefail
cd "$(dirname "$0")/../.."
python3 -I tools/kern-test/ferntest_lesen.py --selbsttest | tail -1 | grep -q "ALLES OK" || { echo "FAIL  GERAET-SKRIPTE (ferntest_lesen.py)"; exit 1; }
IMG="${IMG:-out/ultar-kern-esp.img}"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
LOG="${GERAET_LOG:-$T/log}"
if [ -z "${FORMATIEREN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-volumed --example formatieren \
    --target x86_64-unknown-linux-gnu || { echo "FAIL  GERAET-SKRIPTE (build)"; exit 1; }
  FORMATIEREN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/examples/formatieren"
fi
gcc -O2 -static -o "$T/schreibtempo" tools/kern-test/schreibtempo.c || { echo "FAIL  GERAET-SKRIPTE (schreibtempo)"; exit 1; }
cp "$IMG" "$T/esp.img"
mcopy -o -i "$T/esp.img" "$T/schreibtempo" "$FORMATIEREN" tools/kern-test/geraet-platte.sh tools/kern-test/geraet-stick.sh ::/bin/ \
  || { echo "FAIL  GERAET-SKRIPTE (image)"; exit 1; }
mke2fs -q -t ext4 "$T/daten" 1500M
python3 tools/kern-test/gptimg.py "$T/daten.img" "ultar-data:linux:$T/daten" >/dev/null
echo wichtig > "$T/ultar-probestick"
for s in probe fremd; do # sticks as shops sell them: an MBR with one FAT32 partition
  truncate -s 64M "$T/fs"; mkfs.fat -F 32 -n "${s^^}" "$T/fs" >/dev/null
  [ $s = probe ] && mcopy -i "$T/fs" "$T/ultar-probestick" ::/ || mcopy -i "$T/fs" "$T/ultar-probestick" ::/wichtig.txt
  python3 - "$T/fs" "$T/$s.img" <<'PY'
import struct, sys
mbr = bytearray(512)
mbr[446:462] = struct.pack("<B3sB3sII", 0, b"\0\0\0", 0x0c, b"\0\0\0", 2048, 131072)
mbr[510:512] = b"\x55\xaa"
open(sys.argv[2], "wb").write(bytes(mbr) + bytes(2047 * 512) + open(sys.argv[1], "rb").read())
PY
done
cp "$T/fremd.img" "$T/vorher.img"
QARGS="-device qemu-xhci,id=xhci -blockdev driver=file,node-name=f,filename=$T/probe.img,discard=unmap -blockdev driver=raw,node-name=p,file=f,discard=unmap -device usb-storage,bus=xhci.0,drive=p -drive file=$T/fremd.img,if=none,id=w,format=raw -device usb-storage,bus=xhci.0,drive=w -drive file=$T/daten.img,if=none,id=d,format=raw -device virtio-blk-pci,drive=d" \
  SMP="${SMP:-4}" MEM=2048 WAIT="${WAIT:-900}" timeout 2000 python3 tools/kern-test/qtest.py "$T/esp.img" \
  "/bin/busybox sh /bin/geraet-platte.sh /bin 1" "/bin/busybox sh /bin/geraet-stick.sh /bin voll" "/bin/busybox sync" "/bin/busybox sleep 2" > "$LOG" 2>&1 || true
fail=0
for s in PLATTE STICK; do
  if grep -aq "^GERAET-$s: ALLES OK" "$LOG"; then echo "ok    geraet-${s,,}.sh: $(grep -ac '^OK  ' "$LOG") lines OK so far"
  else echo "FAIL  geraet-${s,,}.sh"; grep -aE "^FEHLER|^GERAET|kein|TEMPO|Laufwerk" "$LOG" | tail -20; fail=1; fi
done
grep -aqiE "kernel panic|PANIK" "$LOG" && { echo "FAIL  kernel panic"; fail=1; }
cut_() { python3 -c 'import sys; f=open(sys.argv[1],"rb"); f.seek(2048*512); open(sys.argv[2],"wb").write(f.read(int(sys.argv[3])))' "$@"; }
cut_ "$T/daten.img" "$T/teil" $((1500 << 20)); e2fsck -y -E journal_only "$T/teil" >/dev/null 2>&1
e2fsck -fn "$T/teil" > "$T/fsck" 2>&1 && ! debugfs -R "ls /" "$T/teil" 2>/dev/null | grep -q geraet- && echo "ok    data disk: e2fsck clean, nothing left of the scripts" \
  || { echo "FAIL  data disk"; tail -5 "$T/fsck"; fail=1; }
cut_ "$T/probe.img" "$T/teil" $((64 << 20))
fsck.fat -n "$T/teil" > "$T/fsck" 2>&1 && mdir -b -i "$T/teil" ::/ | grep -q ultar-probestick && echo "ok    stick: FAT32 with the marker again" \
  || { echo "FAIL  stick"; tail -5 "$T/fsck"; fail=1; }
cmp -s "$T/fremd.img" "$T/vorher.img" && echo "ok    the other stick: not one byte changed" || { echo "FAIL  the other stick was written"; fail=1; }
[ $fail = 0 ] && echo "GERAET-SKRIPTE: ALLES OK" || { echo "--- log (end) ---"; tail -40 "$LOG"; }
exit $fail
