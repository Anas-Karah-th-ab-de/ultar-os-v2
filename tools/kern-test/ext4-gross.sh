#!/usr/bin/env bash
# A file larger than the kernel holds in memory (limit 64 MiB with 1.5 GiB of RAM): `grossdatei
# write` puts 300 MiB on an ext4 named ultar-data (/data) piece by piece, the machine is stopped
# hard, `grossdatei verify` reads it back after the next start, and the host checks with e2fsck
# and debugfs. Needs: mke2fs, debugfs, e2fsck, python3, the image from `IMG=1 scripts/build-kern.sh`.
set -euo pipefail
cd "$(dirname "$0")/../.."
D="$(mktemp)"; DISK="$(mktemp)"; L1="$(mktemp)"; L2="$(mktemp)"; trap 'rm -f "$D" "$DISK" "$L1" "$L2"' EXIT
mke2fs -q -t ext4 "$D" 700M
python3 tools/kern-test/gptimg.py "$DISK" "ultar-data:linux:$D"
run() { # log, command
  QARGS="-drive file=$DISK,if=none,id=c,format=raw -device virtio-blk-pci,drive=c" SMP="${SMP:-2}" MEM=1536 WAIT="${WAIT:-600}" \
    timeout 900 python3 tools/kern-test/qtest.py out/ultar-kern-esp.img "$2" > "$1" 2>&1 || true
}
fail=0
run "$L1" "/bin/grossdatei write /data"
grep -aq "GROSSDATEI: GESCHRIEBEN" "$L1" || { echo "FAIL  GROSSDATEI (write)"; grep -a "GROSSDATEI\|\[fs\]" "$L1" | tail -8; fail=1; }
run "$L2" "/bin/grossdatei verify /data"
grep -aq "GROSSDATEI: ALLES OK" "$L2" || { echo "FAIL  GROSSDATEI (verify after the hard stop)"; grep -a "GROSSDATEI" "$L2" | tail -6; fail=1; }
cat "$L1" "$L2" | grep -aqiE "kernel panic|PANIK" && { echo "FAIL  kernel panic"; fail=1; }
dd if="$DISK" of="$D" bs=512 skip=2048 count=$(( $(stat -c %s "$D") / 512 )) conv=notrunc status=none
e2fsck -fn "$D" >/dev/null 2>&1 || { echo "FAIL  e2fsck after the hard stop"; e2fsck -fn "$D" 2>&1 | tail -12; fail=1; }
debugfs -R "stat /gross" "$D" 2>/dev/null | grep -q "Size: 314572800" || { echo "FAIL  /gross does not have 300 MiB on disk"; fail=1; }
[ "$fail" = 0 ] || { tail -20 "$L1"; exit 1; }
echo "ok    GROSSDATEI: ALLES OK (300 MiB written piece by piece with a 64 MiB memory limit, read back after a hard stop, e2fsck clean)"
