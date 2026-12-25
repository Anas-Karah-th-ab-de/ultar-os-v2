#!/usr/bin/env bash
# A stick gets a new file system while the system runs (OFFEN-PLAN 9.9d): ejected, written through the raw node
# /dev/ultar/wechsel/<name> by the drive service's own code as its own user, mounted again and used. Checked in
# the guest (wechseltest): nobody else opens the node, never while the drive is mounted, never twice, it ends
# with the partition. On the host: fsck of the new FAT32, exFAT and ext4 and the file written on each; the
# bytes before and behind the partition did not change.
# Needs: mkfs.fat, fsck.fat, e2fsck, debugfs, mtools, python3 (fsck.exfat when there), the image from
# `IMG=1 scripts/build-kern.sh`. FORMATIEREN=<static example `formatieren`>: not built here.
set -uo pipefail
cd "$(dirname "$0")/../.."
IMG="${IMG:-out/ultar-kern-esp.img}"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
LOG="${FORMATIEREN_LOG:-$T/log}"
if [ -z "${FORMATIEREN:-}" ]; then
  RUSTFLAGS="-C target-feature=+crt-static" cargo build -q --release --locked -p ultar-volumed --example formatieren \
    --target x86_64-unknown-linux-gnu || { echo "FAIL  STICK-FORMATIEREN (build)"; exit 1; }
  FORMATIEREN="${CARGO_TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/examples/formatieren"
fi
# a stick as shops sell it: an MBR with one FAT32 partition from sector 2048; 1 MiB behind it is not the partition's
python3 - "$T/teil.bin" <<'PY'
import struct, sys
mbr = bytearray(512)
mbr[446:462] = struct.pack("<B3sB3sII", 0, b"\0\0\0", 0x0c, b"\0\0\0", 2048, 131072)
mbr[510:512] = b"\x55\xaa"
open(sys.argv[1], "wb").write(mbr)
PY
truncate -s 64M "$T/fs.img"; mkfs.fat -F 32 -n ALT "$T/fs.img" >/dev/null
{ cat "$T/teil.bin"; head -c $((2047 * 512)) /dev/urandom; cat "$T/fs.img"; head -c 1M /dev/urandom; } > "$T/stick.img"
cp "$T/stick.img" "$T/vorher.img"
cat > "$T/a.sh" <<'EOS'
b=/bin/busybox
for f in "fat32 NEUFAT" "exfat NEUEX" "ext4 NEUEXT"; do
  n=$($b grep -o "/media/usb[0-9]*-2048" /proc/mounts | $b tail -n 1); n=${n#/media/}
  /bin/wechseltest $n /bin/formatieren $f && echo "FERTIG ${f%% *}"
  $b sleep 3
done
$b sync
EOS
cp "$IMG" "$T/esp.img"
mcopy -o -i "$T/esp.img" "$T/a.sh" ::/bin/formate.sh && mcopy -o -i "$T/esp.img" "$FORMATIEREN" ::/bin/formatieren || { echo "FAIL  STICK-FORMATIEREN (image)"; exit 1; }
Q="-monitor unix:$T/mon,server,nowait -device qemu-xhci,id=xhci -blockdev driver=file,node-name=f,filename=$T/stick.img -blockdev driver=raw,node-name=s,file=f"
fail=0
# one kernel start per file system, so that the host can look at each; the loop above goes on from there
for f in fat32 exfat ext4; do
  sed -i "s/^for f in .*/for f in \"$f NEU${f:0:2}\"; do/" "$T/a.sh"; mcopy -o -i "$T/esp.img" "$T/a.sh" ::/bin/formate.sh
  MONITOR="$T/mon" QARGS="$Q" SMP="${SMP:-2}" MEM=1024 WAIT="${WAIT:-120}" timeout 600 python3 tools/kern-test/qtest.py "$T/esp.img" \
    "!device_add usb-storage,id=u,bus=xhci.0,drive=s" "?nachtraeglich" "/bin/busybox sh /bin/formate.sh" "/bin/busybox sleep 3" > "$LOG" 2>&1 || true
  if grep -aq "^WECHSELTEST: ALLES OK" "$LOG" && grep -aq "^FERTIG $f" "$LOG"; then echo "ok    $f: ejected, written by the service alone, mounted again, a file on it"
  else echo "FAIL  $f in the guest"; grep -aE "FEHLER|WECHSELTEST|FORMATIERT|\[fs\]" "$LOG" | tail -20; fail=1; fi
  grep -aqiE "kernel panic|PANIK" "$LOG" && { echo "FAIL  kernel panic"; fail=1; }
  dd if="$T/stick.img" of="$T/teil.img" bs=512 skip=2048 count=131072 status=none
  case $f in
  fat32) fsck.fat -n "$T/teil.img" > "$T/fsck" 2>&1 && [ "$(mtype -i "$T/teil.img" ::/neu.txt)" = neu ] ;;
  exfat) if command -v fsck.exfat >/dev/null; then fsck.exfat -n "$T/teil.img" > "$T/fsck" 2>&1; else echo "note  no fsck.exfat here"; fi ;;
  ext4) e2fsck -fn "$T/teil.img" > "$T/fsck" 2>&1 && [ "$(debugfs -R 'cat /neu.txt' "$T/teil.img" 2>/dev/null)" = neu ] ;;
  esac && echo "ok    $f: checked on the host" || { echo "FAIL  $f on the host"; tail -5 "$T/fsck"; fail=1; }
  cmp -s -n $((2048 * 512)) "$T/stick.img" "$T/vorher.img" && cmp -s -i $((133120 * 512)) "$T/stick.img" "$T/vorher.img" \
    && echo "ok    $f: nothing written outside the partition" || { echo "FAIL  $f: bytes outside the partition changed"; fail=1; }
done
[ $fail = 0 ] && echo "STICK-FORMATIEREN: ALLES OK" || { echo "--- log (end) ---"; tail -40 "$LOG"; }
exit $fail
